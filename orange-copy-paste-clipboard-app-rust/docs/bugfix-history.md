# Bug Fix History

> This is a durable record, not a changelog. Add to it; don't prune it.

**Owns:** regressions. What broke, the root cause, and what now stops it coming back.
The value is the root cause — a fix with no explanation of why the bug was possible is a
changelog entry, not history.
**Not here:** how the system works. Describe only the mechanism the bug turned on, and
link the rest: `docs/architecture.md` for client internals,
`orange-copy-paste-clipboard-backend/docs/architecture.md` for anything on the wire.
**Names:** entries up to #50 use the names of their time. Their "spaces" are now groups,
and their "groups" are now labels.

---

## #1 — Clipboard screen missing entries that paste popup shows

**Symptoms**:

- A copied entry never appeared in the main Clipboard Screen, but did show up in the Quick Paste popup
- After copying more items, the missing entry duplicated itself in the paste popup (appeared twice) and behaved erratically (auto-selected, couldn't be dismissed)

**Root Causes** (3 related issues):

### 1a. Hotkey handler and clipboard watcher race to push the same entry

**File**: `src-tauri/src/runtime/hotkeys.rs`  
When Ctrl+Shift+C was pressed, `handle_copy_shortcut` simulated Ctrl+C then read/pushed the entry. The clipboard watcher _also_ detected the same OS clipboard change and independently tried to push it. The `suppress_next_capture` flag (already used by `copy_entry`/`paste_entry` commands) was never wired into the hotkey handler, so both paths raced.

**Fix**: Threaded the `Arc<AtomicBool>` suppress flag into `register_copy_shortcut` → `handle_copy_shortcut`. The handler now sets `suppress = true` right before `simulate_copy()`, so the watcher skips this change. Only the hotkey handler pushes + emits.

### 1b. Clipboard watcher advances its sequence token before confirming the read succeeded

**File**: `src-tauri/src/runtime/clipboard_watcher.rs`  
The watcher updated `last_token = token` _before_ calling `capture_clipboard_change`. If the OS clipboard was locked (e.g. Explorer still writing CF_HDROP), `read_clipboard_entry()` returned `None` and the change was permanently lost — the entry existed in the OS clipboard but never made it into history.

**Fix**: `capture_clipboard_change` now returns `bool`. The watcher only advances `last_token` when `true` (handled/suppressed/deduplicated). On `false` (read failure), the old token is kept so the next 220ms poll retries the same change.

### 1c. Frontend `get_history` response overwrites event-received entries

**File**: `src/components/app/App.tsx`  
On startup, `get_history` replaced the entire React state. If a `clipboard:new-entry` event arrived before the async response, that entry was overwritten and lost. There was also no mechanism to recover from missed events later.

**Fix**: The `get_history` handler now _merges_ with existing state (preserves event-received entries not in the response). Added a `tauri://focus` listener that re-fetches history whenever the main window regains focus as a safety net against any future desync.

## #2 — Paste popup intercepts clicks / images fail to paste / popup unresponsive after paste

**Symptoms**:

- Pasting copied images (especially from Discord without downloading) via the paste popup would fail to paste.
- Pressing Ctrl+Shift+V would not spawn the popup for several seconds after a failed image paste.
- Clicking on the area where the popup previously existed would paste the entry that happened to be at that screen position.

**Root Causes** (3 related issues):

### 2a. Hidden popup window remains at cursor position — still intercepts clicks

**File**: `src-tauri/src/runtime/popup_windows.rs`  
`hide_popup` only called `win.hide()`. On some Windows/WRY configurations, transparent always-on-top windows can still receive hit-test events even when "hidden" — or there is a brief moment between the hide request and the OS actually removing the window from hit-testing. Since the window stayed at its original screen position (near the cursor), clicking in that area could hit the invisible window and fire a stale `paste_entry` event.
**Fix**: `hide_popup` now moves the window to `(-9999, -9999)` before calling `hide()`, matching the initial offscreen position used during window creation. This guarantees the window cannot intercept clicks regardless of the OS hide timing.

### 2b. Clipboard write fails silently due to contention with watcher / other apps

**File**: `src-tauri/src/clipboard/commands.rs`  
`write_entry_to_clipboard` called `Clipboard::new()` exactly once. On Windows, `OpenClipboard` fails if any other thread or process already has the clipboard open. The clipboard watcher polls every 220 ms and opens/closes the clipboard multiple times during each `read_clipboard_entry` cycle. Discord itself may also hold the clipboard briefly. A single failed open caused the entire paste to silently fail — no Ctrl+V was ever simulated.
**Fix**: Introduced `open_clipboard_with_retry()` which retries `Clipboard::new()` up to 6 times with 50 ms delays. This gives the watcher or external app time to release the clipboard.

### 2c. `simulate_paste` corrupts keyboard modifier state

**File**: `src-tauri/src/runtime/platform/windows.rs`  
`simulate_copy` defensively releases Shift and Ctrl before sending its keystroke sequence, but `simulate_paste` did not. When a delayed paste simulation fired while the user was holding Ctrl+Shift (e.g. pressing Ctrl+Shift+V to reopen the popup), the injected Ctrl-up event released the user's physical Ctrl key in the OS input queue. This caused the global shortcut to fail to register for several seconds.
**Fix**: `simulate_paste` now mirrors `simulate_copy` by sending Shift-up and Ctrl-up before the Ctrl+V sequence.

## #3 — Pasting large images from paste popup takes 5–15 seconds

**Symptoms**:

- Pasting a large screenshot or high-resolution image from the paste popup would freeze the app for 5–15 seconds before the paste completed.
- Small text entries pasted instantly; the delay scaled with image size.
- CPU usage spiked during the delay (zstd decompression + base64 decode + image pixel conversion).

**Root Causes** (2 related issues):

### 3a. Inline base64 image data inflated compressed history size

**Files**: `src-tauri/src/clipboard/history.rs`, `src-tauri/src/clipboard/commands.rs`
Clipboard images were stored as `data:image/png;base64,…` strings directly inside `ClipboardEntry.content`. The full history (including all inline image data) was serialized to MessagePack and compressed with zstd on every flush. A single 4K screenshot could add 10+ MB of base64 to the history. On paste, the entire compressed history had to be resident in memory, and the entry's multi-megabyte base64 string had to be decoded → image pixels → CF_DIB/PNG — all on the main thread before Ctrl+V could be simulated.

**Fix**: Redesigned image storage to be **file-backed**. On `push()`, images with inline data-URLs are immediately externalised to individual files in the `{app_data}/images/` directory (named `{id}_{label}.{ext}`). The entry's `content` field is replaced with the absolute file path. The history file (`history.bin`) now contains only the small file-path string, not megabytes of base64. Removed the `zstd` dependency entirely — plain MessagePack is fast enough without the overhead of compressing mostly-path-string metadata.

### 3b. Image paste decoded pixels unnecessarily when a file path was available

**File**: `src-tauri/src/clipboard/commands.rs`
`write_entry_to_clipboard` always decoded the image data-URL to RGBA pixels and wrote CF_DIB + PNG via Win32 APIs. This pixel conversion was the slowest step (several seconds for large images) and was entirely unnecessary when the image already existed as a file on disk.

**Fix**: `write_entry_to_clipboard` now checks whether the image entry's content is a file path or a data-URL. For file-backed images (the common case after the redesign), it writes **CF_HDROP** instead — the same clipboard format used for file entries. The paste target receives the file directly with zero image decoding, matching Explorer-copy performance. The Win32 pixel path is retained only as a fallback for legacy inline data-URLs.

## #4 — CardMenu (right-click context menu) appears at top-left on first open

**Symptoms**:

- Right-clicking an entry card for the first time spawned the context menu at the top-left corner of the window (0, 0) instead of at the click position.
- Subsequent right-clicks on the same card positioned the menu correctly.

**Root Cause**:

**File**: `src/components/app/card-menu/CardMenu.tsx`
The `CardMenu` component used `useState` to track its position, initialized with `{ x: anchorX, y: anchorY }`. When the component first mounted (before any menu was opened), `anchorX` and `anchorY` were both `0`. The first `useLayoutEffect` that set `pos` from the anchor props triggered a state update + second render, but the first render already painted the portal at `(0, 0)` causing a visible flash.

**Fix**: Removed the `pos` state entirely. The portal's initial `style` now reads `anchorX`/`anchorY` directly. A single `useLayoutEffect` adjusts the element's `style.left`/`style.top` via direct DOM manipulation for viewport overflow correction. This eliminates the two-render cycle and ensures the menu appears at the correct position on every open, including the first.

## #5 — Footer chip overflow: +N button hidden under timestamp in tiles view

**Symptoms**:

- On narrow card widths (tiles view, small window), the "+N" group overflow button and group chips would be clipped behind the timestamp.
- The new "In clipboard" chip exacerbated the issue by consuming extra horizontal space.
- With all base chips (type, pinned, saved, in-clipboard) present, group indicators were completely invisible.

**Root Causes** (2 related issues):

### 5a. Chip measurement did not account for the "In clipboard" chip

**File**: `src/components/app/clipboard-screen/entry-card/ChipBar.tsx` (the chip-measurement logic since moved out of `EntryCard.tsx` into this component)
The chip-overflow measurement measured widths for the type, pinned, and saved chips but did not include the new "In clipboard" chip width. This caused it to over-estimate available space for group chips.

**Fix**: Added a `clipboardMeasureRef` and included its width in the `baseWidths` calculation alongside type, pinned, and saved chip widths.

### 5b. Chip container used `overflow: hidden` causing hard clipping

**File**: `src/components/app/clipboard-screen/entry-card/EntryCard.css`
The `.card-chips` container had `overflow: hidden`, which silently clipped any chips that exceeded the single-row width. Even when the measurement correctly determined no group chips would fit, the +N overflow button was still rendered inside the clipped container and became invisible.

**Fix**: Replaced `overflow: hidden` with `flex-wrap: wrap` on `.card-chips`. Chips now gracefully wrap to a second row when the card is narrow instead of being invisibly clipped. (This fix survives.) A `.card-footer` `align-items: flex-start` tweak was tried at the time but was later superseded when the chips moved into `ChipBar`; `.card-footer` currently uses `align-items: center`. Rewrote the measurement algorithm to:

1. First try fitting all groups without an overflow button.
2. If not all fit, reserve overflow button width before calculating how many groups fit.
3. If even the overflow button can't fit alongside base chips, show 0 groups with no overflow button (chips wrap naturally).

## #6 — Screenshots and image copies produce duplicate history entries

**Symptoms**:

- Taking a screenshot (Win+Shift+S, Snipping Tool) or copying an image from certain apps would add the same image entry to clipboard history twice.
- Both entries appeared identical in the UI, wasting space and confusing the user.

**Root Cause**:

**Files**: `src-tauri/src/clipboard/history.rs`, `src-tauri/src/runtime/clipboard_watcher.rs`
Some Windows apps (Snipping Tool, browsers) write to the clipboard in multiple passes, incrementing the clipboard sequence number more than once for a single copy operation. The clipboard watcher polls every 220ms using `GetClipboardSequenceNumber()` and captured each sequence-number change independently.

On the first capture, `push()` externalised the image from an inline data-URL (`data:image/png;base64,…`) to a file path (`C:\…\images\42_Image.png`), replacing the entry's `content` field. On the second capture (triggered by the second sequence-number increment), the watcher read the same image from the clipboard as a fresh data-URL. The deduplication check (`is_duplicate_top`) compared this data-URL string against the stored file path string — they didn't match, so the image was pushed as a new entry.

**Fix**: Added a `content_hash: Option<u64>` field to `ClipboardEntry`. When an image entry is created, a 64-bit hash of the data-URL string is computed (using Rust's `DefaultHasher`) and stored on the entry. This hash survives externalization — when `push()` replaces the data-URL with a file path, the hash remains unchanged. The `content_matches()` function and `is_duplicate_top()` now compare hashes for image entries instead of raw content strings. This is O(1) with zero I/O, zero base64 decoding, and zero file reads. The hash is session-only (`#[serde(skip)]`) since the dedup issue only occurs within a single 220ms window, not across restarts.

---

## #7 — "Remove from cloud" left rows behind, so storage stayed occupied after clearing the account

**Symptoms**:

- Account & Sync reported `1.1 MB of 50.0 MB` in use immediately after "Remove from cloud" said `Removed 10 items from the server`.
- Repeating the removal, and pressing Sync now in between, changed nothing. The bytes could not be reclaimed by any action available in the app.
- Only reproducible on an account with more than one device, which is why it survived earlier testing.

**Root Cause**:

**Files**: `src-tauri/src/sync/commands.rs` (`sync_unpush_all`), `src-tauri/src/sync/mod.rs` (`entry_states`)

`sync_unpush_all` built its work list from `sync.entry_states()`, which is derived from this device's `id_map.json` — the local record of what *this* device pushed or pulled. It is not, and never was, a view of the account.

So any row another device pushed and this device had never pulled (or had pulled and since forgotten, e.g. after a local clear wrote a deleted marker and dropped the id_map row) was invisible to the button. No tombstone was ever pushed for it, the row stayed live, and because the backend's quota sums *confirmed* blobs (`src/blobs/service.py:_used_bytes`), an image row went on charging the account forever. The client had no other route to those rows: pull is cursor-based and strictly `server_ts > after_ts`, so old entries never come back into view during normal sync.

Two smaller faults made the leak invisible rather than obvious:

- The storage bar only refetched on mount, session restore, sign-in and Sync now — never when a bulk Upload or Remove finished, so even a removal that *did* free bytes appeared to do nothing.
- The result sentence was computed from the local tally, so a removal that missed rows still reported a clean sweep.

**Fix**:

- New `SyncClient::server_entry_keys()` pages `/api/v1/sync/pull` from `after_ts = 0` and returns every live entry key the account owns. Rows owned by other space members are skipped deliberately: entries are keyed `(user_id, client_id, entry_type)`, so a tombstone of ours would not remove theirs — it would insert one of our own carrying the same `space_ids` and take the item down for every member of the space.
- `sync_unpush_all` is now async and tombstones the union of the local keys and the server keys, falling back to local-only when the server is unreachable.
- `sync_server_entry_count` is called after every removal run, and the result sentence reports what the *server* still holds rather than what the local tally believed. A future regression of this class surfaces as `Removed N, but M are still on the server` instead of silently leaking.
- Removal progress counts down `BulkProgressOut::present` (keys sync still knows about at all) instead of un-acknowledged keys. "Not acknowledged" also describes a tombstone that has not gone out yet, so a row with no local record read as already removed on the first poll. `spawn_delete_entry` now claims the key in `in_flight` before spawning its task and holds it through every exit path, so a removal is visible for its whole life.
- The quota is refetched whenever a bulk run finishes, and the bar is labelled "Image storage" with a note that text and notes take no space — the number not moving after clearing hundreds of text entries is correct behaviour, and used to read as a bug.

**Invariant to keep**: `entry_states()` / `id_map` answer "what does *this device* know about", never "what does the account have". Anything account-wide — removal, quota, reconciliation — must ask the server. The three remaining `entry_states()` callers (`sync_push_unsynced`, `sync_preview_unsynced`, `sync_bulk_progress`) are all correctly about local items; keep it that way.

---

## #8 — A shared entry showed the wrong author, and the name changed depending on where you looked

**Symptoms**:

- A note written by one member and shared into a space showed that member's name on one surface and the *viewer's* name on another, for the same note at the same moment.
- The account showing as the author was one that had been able to edit the note earlier.
- Which name appeared was not stable: it depended on the order rows came back from a pull.

**Root Cause**:

**Files**: `src-tauri/src/sync/mod.rs` (merge loop, `author_of`), `src-tauri/src/sync/id_map.rs` (`set_entry_owner`)

Entries are keyed server-side by `(user_id, client_id, entry_type)`. A device that pushes an entry it did not write therefore does **not** update the author's row — it inserts a *second* row carrying the same `client_id` under its own account, and both rows fan out to every member of the space.

The merge collapses both onto one local key (`note:<client_id>`), and two things then decided the outcome by arrival order:

- `set_entry_owner` was a plain map insert, so the last row merged named the author.
- The row's content was merged unconditionally, so the editor's text overwrote the author's on every device.

Pull is ordered `server_ts ASC` (`src/sync/service.py`), so the rival row — pushed later, higher `server_ts` — always arrived last and always won. Meanwhile `mark_entry_remote` *is* sticky, so the entry stayed correctly flagged as "someone else's" for the permission guards. That split is what made the surfaces disagree: the guards said not-yours, the name said yours.

The push guards in `spawn_push_note` and `spawn_push_clipboard_entry` already refuse to publish an entry flagged remote, so a current build does not create rival rows. They are the sending half only — rows already on the server, or written by a device that has not been updated, could still take an entry over on the way in.

**Fix**:

- `set_entry_owner` is sticky like `mark_entry_remote`: the first author on record keeps the entry, and a later row naming somebody else is refused rather than applied. It returns whether the record now names the given account, so a caller can tell agreement from refusal.
- The merge loop drops a rival row whole — content, tombstone and all — via `row_is_authoritative`. An entry has one author; a row from anyone else is not a version of it.
- `author_of` also answers for entries with nobody on record: one this device knows and has *not* flagged remote is one we wrote. Without that, the takeover ran the other way — another member's row could claim an entry of ours.
- Installs already damaged are repaired once, at sign-in: every recorded author is dropped and the pull cursor is rewound, so the server rebuilds them (`clear_all_entry_owners` + `SyncState::authorship_repaired`). A narrower repair — releasing only the impossible pairings — was rejected because a device that merely watched recorded a wrong name that is locally indistinguishable from the truth, so all records go and the rewind re-establishes each author from the `server_ts`-ordered pull (the original always precedes any rival copy). **Cost: one full re-pull per install, once.**
- `useEntryOwners` seeds from `sync_get_remote_entries` before the name map, so an entry known to be someone else's but with no name reads "A member". Dropping the chip because the name is unknown says the opposite of what is true.

**How a regression is caught, not just avoided**: the bug was silent, so the fix is tested at every layer. The rule is a pure function covered by `sync/mod.rs::ownership_tests`; stickiness is asserted at the store (`id_map.rs::tests`); the server itself refuses a rival write (`sync/service.py::_belongs_to_someone_else` returns `not_your_entry` — the layer that matters most, since old client builds keep running), covered in `tests/test_spaces_invites.py`; and a refusal reaches the notification centre (`push_entry_task` routes it through `record_skip`) instead of only stderr.

**Invariant to keep**: an entry has exactly one author, and neither the recorded owner nor the entry's content may change hands on arrival order. Anything that decides authorship must be sticky or explicitly ordered — never last-write-wins.

---

## #9 — One typo in the password after a Google sign-in meant doing the whole Google sign-in again

**Symptoms**:

- Sign in with Google, get to the account-password step, mistype the password. The error is correct: "Incorrect password. It does not match the one this account was encrypted with."
- The field stays live, so retyping it looks like the obvious next move. The second attempt answers **"no pending sign-in, start again"** no matter what is typed.
- The only way to get one more attempt is to go back and repeat the entire browser round trip through Google.
- Closing and reopening the app did not help either: the step could not be restored.

**Root Cause**:

**Files**: `src-tauri/src/sync/mod.rs` (`complete_oauth`), `src/components/app/account-screen/AccountScreen.tsx` (the password stage)

OAuth is two phases. `begin_oauth` finishes the provider handshake and stashes the resulting session in `pending_oauth`, because the session alone is not enough — the account password is the E2E secret and has to come from the user. `complete_oauth` is phase two.

It opened with `.take()` on the stash, *before* the password was validated. The session moved into a local binding, went into `finalize_session` by value, and was dropped when that returned `Err`. Nothing put it back. So the first wrong password did not just fail — it consumed the one session that could have been retried.

Two things then made it look like a bug in the password check rather than a lost session:

- The frontend only calls `resetOauth()` on success, so the stage stayed open with a live input. Correct on its own, and exactly what makes the dead end visible.
- `pending_oauth()` reads the same stash, so the mount-time `sync_oauth_pending` probe could not restore the step after a restart.

A second defect sat next to it. On a first-ever OAuth sign-in the flow also has to give the account a real password, and `update_password` ran *before* `finalize_session` wrote the envelope. A failure in between — a dropped connection on `set_wrapped_umk`, say — left the account with a new Supabase credential and no envelope wrapped under it: signable in, undecryptable. Worse, the next attempt with a *different* password would then be checked against the first one.

**Fix**:

- `PendingOAuth` derives `Clone`, and `complete_oauth` reads a clone. The stash is cleared only after the whole thing has succeeded, so a wrong password leaves the retry the UI is already offering actually working — and a restart can still restore the step.
- The order is reversed for a first sign-in: `finalize_session` writes the envelope first, then `update_password` sets the Supabase credential. A failed attempt now changes nothing server-side, which is what makes the retry safe.
- `update_password` failing is no longer fatal. Sign-in has already succeeded at that point, and returning an error would leave the app signed in while the UI still showed the password step. It logs, and the only thing lost is email-and-password login for that account; Google still works and the envelope matches what was typed either way.

**Invariant to keep**: nothing may be consumed or written server-side before the password that has to match it is verified. The stash outlives every failed attempt, and for a new account the envelope is written before the credential — never the other way round.

---

## #10 — After a Google sign-in the app stayed in the background

**Symptoms**: the browser tab said to return to the app, and the app was still behind everything else. The password step was waiting, unseen. A sign-in that *failed* was worse: the tab said so, the app said nothing, and nothing had focus.

**Root Cause**:

**Files**: `src-tauri/src/sync/mod.rs` (`begin_oauth`), `src-tauri/src/lib.rs` (`dispatch_deep_link`), `src-tauri/src/sync/oauth.rs` (the result page)

OAuth does not use the `orange://` deep link — it uses a short-lived loopback server on `127.0.0.1:53170-53172` as the redirect target. The deep-link path had always raised the window (`show` + `set_focus`); the loopback path never did, because it never went through the dispatcher. There was no `set_focus` anywhere in `sync/`.

The `sync:oauth-ready` event and the `sync_oauth_pending` probe exist to keep the *UI state* correct across the browser hop, and they worked. Neither of them brings a window forward.

**Fix**:

- `focus_main_window` in `sync/mod.rs`, called as soon as the loopback capture returns, on both the success and failure paths.
- `dispatch_deep_link` raises the window *before* parsing the URL, so a bare `orange://` is a usable "bring the app forward" link rather than a silent no-op.
- The loopback result page is rebuilt in the app's own visual language (the `App.css` tokens and the sign-in screen's accent badge) and links to `orange://` as a manual fallback for anyone whose window manager ignores a programmatic focus. It also no longer uses a Unicode check mark, which broke the ASCII-only copy rule — the tick and cross are drawn as inline SVG.

**Invariant to keep**: whenever a flow hands the user off to the browser and expects them back, the app raises itself when the browser half returns. Both outcomes, not just the happy one.

---

## #11 — The password-reset email linked to localhost, and resetting would have lost the data anyway

**Symptoms**: "Send reset link" reported success and the email arrived, pointing at `http://localhost:3000/...`. Nothing served that, so the link was dead on every machine. A user who forgot their password had no way back into their account.

**Root Cause**:

**Files**: `src-tauri/src/sync/supabase.rs` (`recover`), `src-tauri/src/sync/mod.rs` (`reset_password`), `src-tauri/src/lib.rs` (`parse_deep_link`)

Two independent causes, and the second only became visible once the first was fixed.

1. `recover()` sent `{ "email": ... }` and nothing else - no `redirect_to`. GoTrue falls back to the project's Site URL when no redirect is given, and that was a development localhost value. There was also nowhere for a link to land: the backend served no HTML at all.

2. Even with a working link, the reset would have been destructive. The password is only a wrapping key: the UMK is a random account-wide key kept in one envelope, `pw_wrapped_umk`. Setting a new password without re-wrapping that envelope produces an account you can sign into and cannot decrypt - and the old envelope is gone. The account screen said as much, in a note admitting data would be lost.

**Fix**:

- The backend serves `/reset` (and `/join/{code}`), so there is a real page to land on. `recover()` now sends `redirect_to = {server_url}/reset` plus an S256 PKCE challenge, with the verifier in the OS keychain - install-scoped, because the request happens while signed out and the two halves are usually separated by an app restart.
- PKCE rather than the implicit flow: the emailed link carries a one-time code in the query instead of a live access token in the fragment, and the code cannot be redeemed without the verifier, which never left the machine that asked for the reset.
- `parse_deep_link` replaces `parse_join_code` and distinguishes `orange://reset?code=` from `orange://join?code=`. Any other host carrying a code is still a join, because invite links already sent out rely on that.
- `complete_password_reset` re-wraps the **same** UMK, recovered from memory if signed in, otherwise from this machine's device wrap. Only if neither is available does it offer to start over with a new key, and it says plainly what that costs.
- Envelope first, password second. The reverse order can leave an account whose password opens nothing, which is exactly the failure bug #9 fixed in the OAuth path.
- `change_password` for a signed-in user is the same steps minus the code exchange, and cannot lose anything. It is what the account screen offers; the reset link is the fallback.

**Requires one deploy-config entry**: the reset redirect URL must be registered with the identity provider, or GoTrue ignores the redirect and mails the Site URL again. See `orange-copy-paste-clipboard-backend/docs/DEPLOY.md`.

**Invariant to keep**: a password change is a re-wrap, never a new key. Any path that sets a password must have the UMK in hand first, and must write the new envelope before the credential changes.

---

## #12 — Any stray 404 on one route signed the user out and demanded a password

**Symptoms**: reported as sessions ending around backend deploys. The app came back at the sign-in screen with credentials still in the keychain and nothing wrong with them.

**Root Cause**:

**Files**: `src-tauri/src/sync/client.rs` (`run`, `get_device_wrapped_umk`), `src-tauri/src/sync/mod.rs` (`try_restore_session`, `recover_umk_for_reset`), backend `src/auth/router.py`

Silent restore recovers the master key from `GET /api/v1/auth/umk/device`. The client called it through `run(tag, allow_404: true, ...)`, which collapsed a 404 into `Ok(None)` and dropped the response, and `try_restore_session` turned that `None` straight into `RestoreError::Terminal` - the one class that is never retried and always ends in a password prompt.

The backend does answer 404 there deliberately: it is how revoking a device cuts it off, so the terminal handling was right for that case. It was wrong for every other 404. Nothing in `Ok(None)` said which had happened, so a proxy answering for the service, a rewritten path, or a deployment older than the route all read as "this device was revoked".

The rest of the restore path was already careful about this distinction - transport errors, 429, and every 5xx classify as transient and retry unboundedly - which is why the cause was not the deploy itself. A redeploy cannot end a session on its own: the backend stores no session state, it only verifies Supabase JWTs.

**Fix**:

- The route stamps its own 404 with `X-Wrap-Absent: 1`, and the header is documented as part of the contract.
- `get_device_wrapped_umk` returns a three-state `DeviceWrap` instead of an `Option`. Only a 404 carrying that header is `Absent`; an unmarked 404, and a 200 without a wrap in it, come back as errors with no status, which `ApiError::is_transient` reads as retryable.
- `run` hands back the response on an allowed 404 rather than collapsing it to `Ok(None)`, so a caller can still see what it was told. `pull_settings` reads the status for the same answer it read from `None` before, and one `expect("404 not allowed here")` panic path disappeared with the `Option`.
- The header is a marker, not prose. Sniffing the detail string would have worked today and broken the next time the wording moved, which is the failure this repo already had once in the invite path.

**Invariant to keep**: ending a session is a terminal act and needs a positive answer from the server. Absence of a successful reply is never one - if the credentials in the keychain could still work, the restore retries instead of asking for a password.

---

## #13 - One member leaving could make a space unreadable for everyone, forever

**Symptom.** A space that had been working went permanently blank for every
member, owner included. Nothing in the app said why, and rejoining did nothing:
the entries were still on the server, and no key existed that could open them.

**Cause.** A departure was the rekey signal, and the signal was "the server
cleared every wrapped keyring" - the owner's included. A Space Key lives only in
client memory and in those wraps. So between the departure and the owner's next
distribution, the ring existed in exactly one place: the owner's running process.
If that process restarted in the window - a quit, a crash, a reboot, an update -
the previous keys were gone. Reconcile then found an empty ring, minted a *first*
key rather than prepending, and every entry ever shared in the space stayed
encrypted under keys that no longer existed anywhere.

Any member could trigger it, by leaving. Nothing about it needed bad intent, and
nothing about it was recoverable.

**Fix.** The signal moved out of band. `remove_member` clears the *non-owner*
wraps and stamps `spaces.rekey_requested_at`; the owner's wrap stays, so its ring
survives a restart and reconcile prepends to it instead of starting over. The
client reads `rekey_requested_at` rather than inferring a rekey from an empty
wrap, and distribution clears the flag once every member holds a copy.

**Why it is written down.** The old shape looks harmless in the diff - clearing
every wrap is the obvious way to say "everybody needs a new key". What it also
did was delete the only durable copy of the keys that still had to work. A wrap
is not a cache here; for the owner it is the backup.

---

## #14 - A valid token was enough to take over an account's future shared content

**Symptom.** None, which is the point. Nothing broke, and nothing looked wrong.

**Cause.** `POST /auth/keys/register` assigned `profiles.identity_pubkey`
unconditionally. Space Keys are wrapped to whatever sits in that column, so
anyone holding a valid access token - no password, no UMK - could replace it with
a key they owned and be handed every subsequent key distribution for every space
the account was in. The real device would go on failing to unwrap and quietly
retry.

**Fix.** The column is write-once. The identity keypair is derived from the UMK,
so every honest device of an account sends the same value forever; a *different*
value means the caller does not hold the UMK. A change is refused with 409 and
logged. Device keys stay writable - each only ever opens that device's own copy
of the UMK.

**Why it is written down.** It became load-bearing the moment invites started
carrying a pre-wrapped key: that wraps for whatever is in the column, on the
strength of the server's word about who owns it.

---

## #15 - Password reset was a dead end: the recovery code and "start over" could never be reached

**Symptom.** Open the emailed link on the machine that asked for it. The first
attempt answers "this device has never held your encryption key, so a new
password cannot unlock what you synced before" and reveals the two ways out - a
recovery code, or starting over with a new key. Taking *either* one answers "this
reset link was requested on another device or has already been used". Every
retry, and every fresh link, ends the same way. The account cannot be recovered
even by a user willing to abandon all of their synced data, and the old password
still works, which makes it look as though the reset silently did nothing.

**Cause.** Three faults in a chain, all in `complete_password_reset`.

1. It built a fresh `SyncHttpClient` and set the access token, refresh token and
   user id, but never `set_device_id`. `GET /api/v1/auth/umk/device` is
   device-scoped and the backend answers 400 without the header, so the *device
   wrap* - the source that is supposed to make a reset lossless on any machine
   that has signed in before - could never be read. `recover_umk_for_reset` maps
   every non-`Present` answer to `None`, so the honest "unreachable" became the
   very final-sounding "this device has never held your encryption key".
2. The PKCE verifier was cleared immediately after the exchange, whichever way the
   rest of the call went. But the UI only reveals the recovery field and the
   start-over button *after* the first attempt fails (`offerStartOver`), so
   finishing a reset is inherently a second attempt - and every second attempt
   died at `load_reset_verifier`.
3. Keeping the verifier would not have been enough. The emailed code is one-time
   at Supabase and the first attempt had already exchanged it successfully, so the
   retry had nothing left to redeem.

**Fix.** The exchanged session is held in `SyncClient::pending_reset` and reused
by later attempts instead of re-exchanging a spent code; it is dropped once the
reset completes, and by `sync_cancel_password_reset` when the panel closes, since
it is a live credential. The device id from `sync_state` is set on the client
before the wrap lookup. The verifier message now separates "already used" from
"requested from a different install", which are different problems with different
answers.

**Why it is written down.** Two lessons, and the second is the expensive one.
Sending a request without the header a route requires does not fail loudly; it
fails as an ordinary error that a `_ => None` arm turns into a confident, wrong
statement to the user. And a flow whose escape hatch only appears *after* a
failure is a multi-attempt flow whether or not it was designed as one - so
anything single-use it consumes on the first pass has to be preserved for the
second. This one made accounts unrecoverable, which is the worst outcome the
sync feature has.

---

## #16 - Every launch announced that your spaces were "ready", once per space

**Symptom.** Opening the app produced a row per space in the notification centre
- `"<space>" is ready`, `You can read it now.` - every single time, on an account
that had had those spaces for days. Three spaces meant three rows, three unread
badges, and a sound, at every launch.

**Root cause.** The space keyring is memory-only by design: it never touches
disk, so it is unwrapped from the server's key rows on every start.
`reconcile_spaces` treated "the in-memory map did not have this key and now does"
as "the user has just gained access", which is true exactly once per install and
false on every launch after it. Keying the row on `space-key:<id>` did not help;
`upsert` collapses repeats within one feed, but the announcement is genuinely
re-raised on a feed the user has since cleared.

**Fix.** `SyncState::spaces_announced` records the spaces the user has already
been told about, and `mark_space_announced` gates the row. Ids only, so nothing
about the key material moves to disk. The `space:key-received` event still fires
every time - the UI does need to know the feed is decryptable now.

**Why it is written down.** A durable claim cannot be answered from ephemeral
state. "Is this new?" asked of a map that is empty at every startup always
answers yes, and the answer looks correct in a dev session where you sign in once
and watch it happen for real. The general form: when a notification says
*something changed*, the thing it compares against has to outlive the process, or
the notification is really reporting that the process started.


---

## #17 - The app drew a sign-in form over a session it was busy restoring

**Symptom.** Users were signed out of cloud sync on app or machine restart,
repeatedly, for weeks, across six releases that each hardened some part of the
credential path.

**What the evidence said.** Nothing was ever rejected. Across the identity
provider and our own backend the records were clean:

- Every session's newest refresh token was unrevoked. No token family had ever
  been killed by reuse detection.
- No 4xx from GoTrue: every `/token` call returned 200.
- No 4xx from our own backend on `POST /auth/bootstrap` or
  `GET /auth/umk/device` across the retained logs. Successful restores were
  plainly visible in them - `bootstrap 200`, `umk/device 200`, socket accepted.
- Sessions were being *abandoned*, not revoked: a handful of rotations each, then
  silence, while the user started a new one.

Six rounds of fixes had gone at refresh-token durability. No refresh token had
ever failed.

**Root cause.** `sync_restore_session` awaited the whole restore, and the UI had
no way to know one was running.

`App.tsx` initialised `restoringSession` to `false` and only set it from the
command's reply. `AccountScreen` renders the "Reconnecting to your account" card
when `restoringSession` is true and the full "Welcome back" sign-in form when it
is false - so that card could only ever appear *after* an attempt had already
failed transiently. For the entire duration of the attempt the app showed a
password field.

That duration is not short. Between the refresh grant, the restore timeout, and
the transport retry ladder applied to both the bootstrap and the device-wrap
call, a restore can run to several minutes end to end, and reliably tens of
seconds whenever the backend had spun down while idle - exactly its state when
someone boots their machine in the morning.

So: the user restarts, opens the Account screen, is told to sign in, and does.
Google sign-in is two clicks. A second session is minted, the first is abandoned
with a valid refresh token that is never presented again - which is why the
server side of this bug is completely silent, and why every fix aimed at the
token missed.

**Fix.**

- `sync_restore_session` no longer awaits the restore. It answers whether a
  session is *coming back* - from `AppState.sync_client`, `SyncConfig`, and
  `SyncClient::has_stored_session`, none of which touch the network - and hands
  the attempt to `SyncClient::spawn_session_restore`. The outcome arrives on
  `sync:session-restored` / `sync:restore-gave-up`, which the UI already listened
  for, so the frontend needed no change: `restoring` is now true from the first
  instant and the reconnecting card is what users see.
- Six related credential-path defects, each of which could end a session on its
  own, were fixed in the same sweep. All shared one shape: an ambiguous or
  transient failure was treated as a terminal verdict about the credential. For
  example, `try_restore_session` aborted when a rotated refresh token failed to
  reach the keychain - destroying the account's only live credential - and now
  records the fault and carries on; a bare 401/403 on a restore call (the backend
  answers 401 when it cannot reach the JWKS endpoint, and `HTTPBearer` answers 403
  before a route is entered) was `Terminal` and is now `Unavailable`, retried under
  the existing cap; and Windows Credential Manager's zero-length `Ok("")` could be
  spent as a refresh token, so `read_secret` now reports empty as absent.
- Backend: `PyJWKClientConnectionError` now answers `503` with `Retry-After`
  instead of 401, and `jwt.decode` takes 30 s of leeway. See the token
  verification section of
  `orange-copy-paste-clipboard-backend/docs/architecture.md`.
- `try_restore_session` yields to a manual sign-in that landed while it was away,
  instead of tearing two sessions into one.

**Invariant to keep**: **a slow answer is not a negative answer, and the UI has to
be able to tell.** Any command the interface uses to decide "is this person signed
in" must be able to say "working on it" as its *first* answer, not only as a
report on something that already failed. The moment such a command can only speak
once it is finished, every second it spends is a second the app spends claiming
the user is signed out.

The corollary is a debugging one, and it cost weeks here: when a client reports a
sign-out and the identity provider and the resource server both show a clean
record, stop looking at credentials. Nothing rejected anything. Look at what the
app does while it is waiting.

## #18 - Relaunching the app could destroy the session the old copy was renewing

**Symptom.** The same complaint as #17 - signed out after a restart - from users
whose crash log showed a restore that had been working seconds earlier. Rarer
than #17 and, unlike it, entirely real: the credential genuinely was gone.

**Cause.** `kill_previous_instance` runs before the Tauri builder exists, so any
launch that is not a `--trigger` relaunch force-kills the running copy and takes
over. Force is the operative word: `taskkill /F` is a `TerminateProcess`, which
gives the victim no chance to finish anything.

Meanwhile the victim may be spending a refresh token. GoTrue revokes one the
instant it is presented, so between the request and the keychain write the
account's only live credential exists nowhere but that process's memory. Kill it
there and the keychain keeps the spent token; every later launch presents it,
Supabase reuse detection revokes the family, and the user needs a password. The
window is small - one HTTPS round trip plus a keychain write - but it is open
during startup, which is exactly when a second launch is most likely, and the
startup restore is itself a rotation.

Three other exits had the same hole with nobody to blame but us. `RunEvent::Exit`
flushed the stores but waited for nothing, so a tray quit landing mid-rotation
lost the token. `health_restart_app` and `updater_install` bypass the event loop
altogether. And `updater_install` had a second, separate defect: on Windows the
plugin hands off to the installer and ends the process from *inside*
`install()`, so the `flush_dirty_stores` written on the line below it had never
once run on the platform that matters - every update quietly dropped the last
few seconds of captures.

**Fix.** `sync::client::RotationGuard` marks the window, entered at both places a
token is spent - `refresh_access_token`, and the restore path in `sync/mod.rs`,
which bypasses `refresh_lock` and so is invisible to anything in `client.rs`. It
increments a process-wide count and writes a marker file naming this pid.

- The count is what the exit paths poll. `RunEvent::ExitRequested` prevents the
  exit once, drains on a worker thread and re-issues it; `health_restart_app` and
  `updater_install` drain inline, because a restart carries its own exit code and
  the runtime ignores an objection to it. The updater's flush moved above
  `install()` along with the drain, which fixes the capture loss too.
- The file is what a *relaunch* polls, because the victim never learns it is about
  to die. `wait_out_rotation` holds the kill while the marker names a process it
  is about to terminate. A marker abandoned by a crash names a pid that is not a
  victim, so it costs one file read rather than the full wait.
- `EXIT_DRAIN_MS` is 3 s, sized from the keychain write's own retry ladder so a
  rotation that is going to succeed is not cut off one step from the end. A
  timeout is recorded and never enforced.

**Not fixed, deliberately.** The window opens the moment GoTrue commits, which is
inside an await no exit hook can reach. A process that dies while the response is
still on the wire never had the replacement token. Closing that needs a
write-ahead marker, and a marker changes what the next launch is allowed to
conclude from a rejected token - which is the classification logic #17 just
settled.

**Invariant to keep**: **a process that can be killed must never be the only
place a credential exists.** Where that cannot be arranged, whoever ends the
process - including a future copy of the app itself - is the one that has to wait.

## #19 - Cloud sync ran without its background loops for the whole session

**Symptom.** In Passive mode, nothing arrived until the user pressed Sync now.
Reminders never fired. Restarting the app did not help; toggling sync off and on
did, which is what made it look like a settings problem.

**Cause.** Two construction sites for one object. `setup_runtime` built a
`SyncClient` and put the `Arc` straight into `AppState`; `get_or_create_client` in
`sync/commands.rs` built one *and* started `spawn_background_pull_loop` and
`spawn_reminder_loop`, which are called from nowhere else.

So whenever sync was already enabled at launch - the normal case for anyone using
it - the boot path won the race to install a client, and no command could ever
repair it: `get_or_create_client` returns early when one is already there. The
loops were unreachable for the life of the process. Toggling sync off and on
cleared the slot and let the command path build the complete one.

**Fix.** The boot path calls the same helper, split as
`get_or_create_client_with(state, app, config)` so startup can pass the config it
has already read. The `enabled` gate stays at the call site, because the helper
deliberately does not consult it - a sign-in has to be able to build a client
before sync was ever turned on.

Making the loops actually run exposed two things that had been rare enough to
ignore, and both are fixed here rather than left as a periodic hazard:

- `flush_and_pull` had no re-entrancy guard. Five things trigger it, and two at
  once start from the same cursor, walk the same pages, race each other writing
  `last_server_ts`, and re-download the same blobs off a metered quota. It is now
  serialised on `flush_lock`.
- `PendingQueue::drain` cleared the queue file before sending anything, so for
  the length of the flush the ops were on neither the disk nor the server. A lost
  `Push` is recovered - the server deduplicates by `client_id` - but a lost
  `Delete` is not: the tombstone is the only record of the deletion, so losing it
  leaves the row on the server and the next pull hands the entry back. Ops now
  move through `sync_pending.inflight.json`, which `load` folds back in.

**Invariant to keep**: **one constructor per thing that has to be started, not
just built.** A second construction site does not merely duplicate code; it
creates a state the first site can reach and the rest of the program treats as
complete. The tell is a bug that a restart does not fix but toggling the feature
does.

## #20 - The spaces list returned 500 whenever Redis had been left alone

**Symptom.** `GET /api/v1/spaces` failing with
`redis.exceptions.ConnectionError`, so the Spaces screen loaded with nothing in
it. Intermittent in a way that pointed at nothing: it cleared on a retry, and it
came back after any quiet spell.

**Cause.** `redis.asyncio.from_url` constructs the `ConnectionPool` itself, so it
inherits none of the defaults `Redis.__init__` would have applied - no retries,
no health check, no timeouts. A connection the peer had closed while the service
was idle therefore raised on its first use instead of being reconnected, and
`ConnectionPool.ensure_connection` raises from outside the retry wrapper anyway.

What turned that into a 500 is where the read sat. Every field of a spaces
response comes from Postgres except one: `online`, a presence hint. Postgres had
already answered in full, and the request was then failed by the one value on it
that nothing authorizes anything against.

Three more failures were in the same file, all of them the same shape:

- Presence was read per member - one `SMEMBERS` plus one `EXISTS` per device,
  for every member of every space in the list. Configuring a read timeout, which
  is part of the fix, would have multiplied that timeout by the size of the
  account.
- The pub/sub listener had no supervisor, so a single `RedisError` ended
  realtime delivery for the life of the process. It also cannot rely on
  `health_check_interval`: `check_health` runs from `parse_response`, which a
  listener blocked in a read never reaches. Keepalive is what notices a dead peer
  there, and a `socket_timeout` would tear the subscription down on every quiet
  interval - so that one client omits it deliberately.
- Fan-out publishes raised, and every one of them runs *after* its write has
  committed. That answers 500 for work that succeeded.

**Fix.** One `client_kwargs(blocking_reads=)` builds both clients, so the
difference between the request pool and the listener is stated in one place with
the reason attached. `presence_for_users` batches a whole space into two
pipelines and degrades to "everyone offline". The listener is supervised with
backoff to a ceiling; publishes are best-effort behind a dropped-event gauge on
the admin metrics route.

`user_is_online` was left raising on purpose. Its two callers decide things -
publishing user-offline on socket teardown, and the sweeper evicting a device -
and reporting offline there announces that a user with live devices went away,
with nothing to correct it, because the online announcement only fires on
connect.

**Invariant to keep**: **a value that is only displayed must never be able to
fail a response the rest of which is already correct.** The test is not how
reliable the store is, it is what the caller does with the answer: a hint
degrades, a decision raises. Keeping both in one helper is what made this
possible, so they are now two, and the boundary is the docstring.

## #21 - Spaces disappeared because the deploy shipped code its database had never seen

**Symptom.** Immediately after a release, a user's spaces were gone. The screen
loaded and listed nothing; the account, the memberships and the owned spaces were
all still in Postgres, untouched.

**Cause.** Revisions `0017_space_key_handover` and `0018_space_join_requests`
were merged but had never been applied. Pushing the backend to `main` is what
triggers a deploy, so the push published code that selected columns and a table
the live database did not have, and `GET /api/v1/spaces` 500'd on
`relation ... does not exist`.

Nothing caught it and nothing was going to. The deploy pipeline runs no migration
step against the live database (see
`orange-copy-paste-clipboard-backend/docs/DEPLOY.md`), so a green deploy says
nothing about the schema either way. `pytest` cannot catch it either: the harness
builds its schema with `Base.metadata.create_all`, so a table can exist for every
test and be absent from every real database.

Then the recovery was delayed by the tool meant to perform it. The **Migrate
database** workflow was dispatched with its default `action=current`, which is
read-only. It went green, and because that action wrote only to the job log and
never to the run summary, the run page was blank - which reads exactly like a
migration that had nothing to do. The schema stayed at `0016` through a run that
looked like the fix.

**Fix.** `0017` and `0018` applied, and the workflow made incapable of being
silent: every run writes where the database stands whatever action it was given;
a read-only run that finds pending revisions warns and prints the dispatch that
would apply them; `run-name` states whether the run applies changes; an `upgrade`
re-reads the revision afterwards and fails if the database did not move; and an
unreachable database now fails the step instead of being reported as an empty
one. `orange-copy-paste-clipboard-backend/docs/DEPLOY.md` documents the workflow
and no longer implies a deploy migrates.

**Not fixed, deliberately.** `action` still defaults to the read-only `current`.
A default that writes to a production database is a worse failure than a default
that reports, and reporting is now loud enough that skipping the second step is
hard rather than silent.

**Invariant to keep**: **a green run is not evidence; the revision is.** Any step
that can succeed without doing the thing has to say which of the two happened -
a job that reports nothing will be read as a job that found nothing to do, and
that reading is unfalsifiable from the outside. The deployment order follows from
the same point: migrate first, deploy second, and read the revision back.

---

## #22 - One large copy took the app from 15 MB to several GB and crashed the UI

**Symptom.** Copying the contents of a 500 MB text file took the process from its
usual 11-15 MB to 6-8 GB. The window crashed, and the app was slow and unresponsive
after a restart - which made it look like a leak that survived the process.

**Cause.** History capped how *many* entries it held (`MAX_HISTORY`, 100) and
nothing capped how large one could be. That is only a problem because an entry is
not stored once. On the way to the user a single capture is duplicated into: the
dedupe check (`is_duplicate_top` called `top(1)`, which **cloned** the previous
entry on every clipboard change), the store (`push` clones to return the inserted
entry), JSON for `clipboard:new-entry` and then a UTF-16 string in the main
webview, the copy-popup payload and the paste-popup payload in two more webviews,
`crypto::encrypt` plus its base64 and the `push_req.clone()` kept for the queue,
and a full MessagePack buffer on every flush. Roughly a dozen copies of whatever
one entry holds, several of them at twice the size in UTF-16.

Two frontend paths then made it feel worse than it was. `matchesQuery` built
`entryText(entry).toLowerCase()` - a fresh full-length copy - per entry per render,
and again per dimension for the filter option counts, so every keystroke in the
search box allocated the whole history over again. And the entry viewer rendered
the content into a single `<pre>`, which is what actually took the window down.

It looked like a leak because it behaved like one: the entry was persisted, so it
was reloaded on the next launch and every copy of it was made again.

**Fix.** `MAX_TEXT_BYTES` (4 MiB) bounds one text, rich-text or file-list entry,
enforced at the three doors an entry can come through - capture, the sync merge,
and load. Capture measures the OS handle with `GlobalSize` before `arboard`
decodes anything, so on Windows an oversized payload is never allocated at all;
`read_clipboard_capture` returns a three-state `Capture` so a refusal is *handled*
rather than retried, which matters because the watcher re-reads anything it did not
handle every 220 ms. `drop_oversized` prunes a history file written before the cap,
which is what stops the fault surviving a restart. The dedupe compares in place
(`top_matches`), and the search box compiles one case-insensitive `RegExp` per query
instead of lowercasing every entry.

A refused copy always shows the app's own toast, ignoring both
`notification_enabled` and `notif_copy`. That is deliberate: the copy and paste
toasts confirm something that worked and the user already knows about, but this one
reports something that did *not* happen, and the only other sign of it is the
item's absence from a list.

**Also found, same class.** `get_file_preview` called `fs::read(path)` and *then*
checked the length against its limit, so asking for a preview of a 30 GB video read
all 30 GB into memory to throw it away. It measures `metadata().len()` first now.

**Invariant to keep**: **a bounded count of unbounded items is not a bound.** Every
store that fans its contents out - to a webview, to disk, to ciphertext - has to cap
the size of one item, not just how many it keeps. And the size check belongs where
the bytes enter the process, not where they hurt: a limit tested after the
allocation it was meant to prevent has already been paid.

---

## #23 - Removal placeholders sat under the wrong day and accused the reader of moderating themselves

**Symptom.** Two complaints about the same rows. A placeholder for an item taken
out of a space appeared in a date group of its own, keyed to the day of the
removal rather than the day the item sat on, so it read as an unrelated row with
nothing around it to say what it referred to. And the text said "A space owner
took this item out of the space" to the space owner, about an item they had
taken out themselves.

**Cause.** Two facts the feed needs were never written down, so both were
inferred.

*Placement.* `feedTimestamp` had only `deleted_at` to place a placeholder - when
the removal happened, nothing about when the item sat. Yet the item's own
timestamp is still readable whenever a marker is written, either from the local
copy or off the tombstone that announced it.

*Wording.* The copy branched on `by_author`, a *relation* between two ids
computed upstream rather than a fact recorded on the spot, wrong in two ways that
both land on this reader: a payload missing either id was reported as moderation,
and the backend records `author_id` against a row that may not be the remover's
(it clears every row carrying that `client_id`), so an owner removing their own
item is told a space owner moderated them.

**Fix.** Record both facts instead of deriving them. `DeletedMarker` gains
`entry_ts` (the item's own time, read while the copy is still there) and
`removed_by` (the actor as an id); the feed places by `entry_ts` and compares
`removed_by` with this account's own id, so "You" is a fact. `by_author` is then
computed locally against the author of the copy *this device holds*, with the
wire's value kept only as a fallback when there is nothing to compare.

The backend half was fixed in the same pass: `remove_entry_from_space` prefers
the remover's own row when choosing which author to record, and the wire contract
in `orange-copy-paste-clipboard-backend/docs/architecture.md` now says outright
that `author_id` is advisory and a client must not compute "did the author remove
this" from it. The record cannot be made fully correct at its current granularity
(one row per (space, entry), several authors for one `client_id`), which is the
other reason the client stopped depending on it. Older records without the fields
(`#[serde(default)]`) drop the actor claim entirely, reading "This item was taken
out of the space".

**Invariant to keep**: **a relation between two ids is not a fact - record the
id.** `by_author` had to be computed by whoever published the event, from fields
that may not have arrived, and every consumer inherited the mistake with no way
to check it. An id can be compared against a known one at the point of use, and a
comparison that cannot be made is visible as such rather than defaulting to a
wrong answer about a real person.

## #24 - An image copied offline was dropped, and never synced even after reconnect

**Symptom.** With no connection, the notification centre showed "N items were not
sent - Image upload failed: could not reach the server". When the connection came
back, those images still never synced. Text copied in the same window did sync on
reconnect; only images were lost.

**Cause.** An image entry stores its bytes in a blob, so its push uploads the blob
*first* and then sends an entry that points at it. `spawn_push_clipboard_entry`
ran the blob upload before building the push, and on any error at all recorded a
skip and returned. `upload_image_blob` flattened its error to a plain string, so
"the host could not be reached" (a transport failure, no HTTP status, transient by
definition) was indistinguishable from "the server refused this body" (a 413 or a
402, permanent). Both were reported to the user as "not sent" and dropped.

Text never hit this. A text push has no blob, so it reaches `push_entry_task`,
which on a transient failure queues a ready-to-send `PendingOp::Push` that the
next flush retries. An image could not use that queue: the blob was never
uploaded, so there was no `blob_key` to serialize, so there was nothing to park.

**Fix.** `upload_image_blob` now returns whether the failure was retryable
(`request-upload`'s `ApiError::is_transient`; the transfer and confirm stages run
only once connected, so a drop there is retryable too). A retryable failure no
longer records a skip - it queues a new `PendingOp::PushLocal { client_id }`, a
queue op that carries only the id. On the next flush that op re-reads the local
entry and re-runs the whole push, blob and all; if the server is still unreachable
its own image branch queues a fresh `PushLocal`, so a connection that never comes
back cannot drop the entry. A genuine refusal (over 5 MB, or the account full) is
still a recorded skip, because retrying it forever would tell nobody. The entry
carries the amber "waiting to upload" badge the whole time, the same as a queued
text push.

**Invariant to keep**: **a failure that is a wait must not be reported as a
refusal.** The two are the same `Err` at the call site and only the status tells
them apart; collapsing them to a string threw away the one bit that decided
whether the user's data was recoverable.

## #25 - Realtime sync sat idle in the tray until the window was reopened

**Symptom.** On Realtime, an item copied on another device did not appear until
the user opened the app from the tray; likewise a local push made while briefly
offline did not go up on its own. Bringing the window to the front fixed it every
time, which made it look like the app only synced when watched.

**Cause.** The only thing that flushed the pending queue and pulled the delta in
the background was `sync_catch_up`, wired to the window **refocus** event. While
minimized to the tray the window never refocuses, so that path never ran. The two
mechanisms that should have covered it did not: the WebSocket reconnect handler
reconciled spaces on connect but never flushed or pulled, and the 5-minute
background loop fired only in Passive mode (`due = mode == Passive`). So a Realtime
device that lost its socket - laptop sleep, a NAT recycle, a network blip - came
back on the socket but never caught up on anything sent during the gap, and a push
that queued on a transient failure sat until the user happened to focus the window.

**Fix.** Two triggers, matching the two gaps. The reconnect handler now runs a
`flush_and_pull` after its spaces reconcile whenever the mode is not Manual - the
socket only carries what arrives after it comes up, so this is what recovers the
gap. And the background loop runs in every non-manual mode, not just Passive: a
delta pull from `last_server_ts` is one request that returns nothing when the
socket already kept up, but it flushes a queue no socket event happened to touch.
Manual mode is untouched - it still goes up only on Sync now.

**Invariant to keep**: **a mode that syncs on its own must not depend on the window
being visible.** Refocus is a fine *extra* nudge, but making it the only
background trigger meant the product quietly stopped working exactly when it was
doing its job - running in the tray.

## #26 - The delete confirmation flooded the IPC bridge and Windows killed the message queue

**Symptom.** Opening the delete confirmation from either quick popup (copy or
paste) spewed an unbounded flood of `PostMessage failed ; is the messages queue
full? Error code 0x80070718 - Not enough quota is available to process this
command.` (`ERROR_NOT_ENOUGH_QUOTA`). The main window's bulk-delete dialog never
did it.

**Cause.** `ConfirmDeleteDialog` resolves an entry's origin in an effect that
depended on the `entryKeys` **array**, and `describeDelete` sets state with the
result. The popups render the dialog with a fresh array literal every time -
`entryKeys={[`clipboard:${entryId}`]}` - so each render produced a new array
*identity*. New identity -> effect re-runs -> four `invoke`s + `setOrigin` ->
re-render -> new array -> effect re-runs, with nothing to break the cycle. Each
turn of the loop posts several messages across the Tauri IPC bridge, and Windows
caps a thread's message queue (default 10000 posted messages, `USERPostMessageLimit`),
so the queue saturates in a fraction of a second and every subsequent post fails.
App.tsx escaped it only by luck: it holds the keys in state, so the array identity
happened to be stable.

**Fix.** Key the effect on a primitive instead of the array: `keyStr =
entryKeys.join("\n")`, deps `[open, keyStr]`, and split the string back into keys
inside the effect. Two renders with the same keys now produce the same dependency,
so the lookup runs once per open no matter how the caller builds the array. Fixed
centrally in the dialog so no call site has to remember to memoize.

**Invariant to keep**: **never depend on an array or object passed as a prop in a
`useEffect` that sets state - key on a primitive derived from it.** A parent that
builds the value inline (the common, reasonable thing to do) hands you a new
reference every render; combined with a `setState` in the effect that is an
infinite loop, and on Windows it manifests not as a hang but as a message-queue
quota failure several layers away from the cause.

## #27 - A received item, once deleted, could come back showing as yours

**Symptom.** After deleting an item another member had shared ("remove from my
devices"), a file or image item would reappear in the Spaces feed some time
later, attributed to **You** instead of its real author. It was intermittent and
only ever hit file/image entries.

**Cause.** Two defects that only bite together. Deleting a received item is meant
to keep the record of who wrote it: `spawn_delete_entry` calls
`forget_received_copy`, which drops the local copy and the server id but keeps the
`remote_entries` flag and the `entry_owners` name, precisely so the entry can
never later be taken for an unsynced local one. But the tombstone-push success
path (and its queued-flush twin) then called `id_map.remove_entry`, which wipes
exactly those two records. The `remove_entry` predated the "remove from my
devices" feature - it was written for an owned delete, where dropping the server
id is correct - and the feature added `forget_received_copy` above it without
removing the wipe below it, so the two directly contradicted each other. Once
`remote_entries` no longer held the key, `is_remote_entry` returned false and the
feed rendered the item as ours.

That alone only left a placeholder, because a delete removes the local copy first.
The second defect kept the copy on screen: file and image bodies merge on a
separate async blob task, and that task re-adds the history row (and re-affirms
authorship) when the download finishes. A pull or socket re-delivery of the
author's live row during the delete starts such a task; it lands its
`upsert_synced` **after** the delete removed the copy but around the same time as
the deferred `remove_entry` - so the row is present while its remote flag is gone.
Text entries have no blob task, so they never showed the live "You" card.

**Fix.** Two parts. The delete paths run `remove_entry` only for an owned item;
for a received one the copy is already forgotten and the authorship is left
standing. And both blob merge tasks check for a `content_gone` deletion marker
under the id_map lock right before `upsert_synced`, and skip the re-add if the
item was deleted while the blob was in flight - so a removed item stays removed
instead of racing back in.

**Invariant to keep**: **a received item's authorship (`remote_entries` +
`entry_owners`) must outlive its local copy.** It is the only thing standing
between "someone else shared this" and "this is mine to publish", and every path
that drops the copy has to use `forget_received_copy`, never `remove_entry`,
unless the item is genuinely being deleted for everyone. And an async merge that
re-adds a row has to re-check that the row was not deleted while it was working -
the delete that ran meanwhile left a marker for exactly that reason.

## #28 - The "somebody asked to join" notification offered a dead "Join" button that never cleared

**Symptom.** When someone asked to join a space this user could approve for, the
notification read "Somebody asked to join" with **Join** and **Decline** buttons.
Pressing Join did nothing, and the row stayed - buttons and all - even after the
person had been let in from the Spaces screen. The label was also wrong: the user
is not joining, they are letting someone else in.

**Cause.** A join-request knock and an invite received both use the
`space_invite` notification kind, so the popout rendered both with the invite's
buttons and its `answerInvite` handler. But `answerInvite` acts on
`n.data.invite_id`, and a knock (`note_join_requested`) carried only `space_id` -
no invite id - so the very first line, `if (!inviteId) return;`, made Join a
no-op. Nothing ever resolved the knock either: `notifications_refresh` reconciles
invites received, not join requests, so the row had no path back to "answered"
and sat in the feed indefinitely.

**Fix.** Three parts. `note_join_requested` now stores `request_id` (and
`space_name`) on the notification, which is what the buttons act on. The popout
tells the two shapes apart by that field: a knock (`request_id`) shows **Accept**
/ **Decline** wired to `space_approve_join` / `space_decline_join`, while an
invite (`invite_id`) keeps **Join** / **Decline**. Approving from the knock
passes no requester key - the approval still lands and the space key reaches the
new member on the reconcile the command already spawns. And both approve/decline
commands now resolve the knock (`space-join:{request_id}`) to "Let in" /
"Declined" and commit, so answering from **either** surface - the notification
buttons or the Invites list - retires the row and shows the outcome.

**Known gap**: a knock answered by a *different* approver still lingers on this
device until dismissed - there is no per-request "resolved elsewhere" event the
way invites have one. Resolving at the shared command covers the common case
(the same user approves); the cross-approver case is left for when the server
publishes a resolution event, tracked in backend issue
`RoverTools-Orange-Copy-Paste-Backend#22`.

---

## #29 - Relaunching the running app replaced it with a fresh copy instead of surfacing it

**Symptom.** Launching the app while it was already running in the background -
from the taskbar, a second click of the icon - flashed the startup toast and left
the app in the background instead of bringing its window forward. Task Manager
showed one process throughout, which is what made it look like a focus bug rather
than a relaunch bug: the running copy was never surfaced. A first fix (0.3.3),
which routed the single-instance callback through the tray's `show_main_window`,
did nothing, and looked from the outside like the focus call simply failing.

**Cause.** Two startup mechanisms that cancel each other, and the order decides
which wins. `run()` calls `kill_previous_instance` before the Tauri builder
exists, so any non-`--trigger` launch force-kills the running copy and takes over
(the same call behind #18). The `tauri-plugin-single-instance` plugin, registered
first inside the builder, is meant to do the opposite: detect the running copy,
forward this launch's argv to it over `WM_COPYDATA`, and exit - leaving the
original alive to raise its window in the callback.

The kill runs first, so the plugin never gets the chance. By the time the new
instance's plugin setup looks for a primary, `kill_previous_instance` has already
terminated it, so the new instance finds nothing, becomes primary itself, and
runs the full `.setup()` closure - which is the only place the splash is shown.
The focus callback added in 0.3.3 was therefore dead code on a normal launch:
the instance that would have received the `WM_COPYDATA` and run
`show_main_window` was killed a moment earlier. A PID trace made it plain -
launch a second copy and the *old* pid dies while the *new* one survives, the
inverse of a single-instance handoff.

The trap in the evidence: "one process" was true at every glance but it was a
*different* process after each relaunch, so watching the count never revealed the
replacement. Only polling the pids across the launch showed the old dying and a
new one taking its place.

**Fix.** A plain relaunch no longer kills - it defers to the single-instance
plugin, which forwards to the running instance and raises it. Killing is kept
only for the two launches that genuinely must replace a running copy: a dev
rebuild (`cfg!(debug_assertions)`), and the app restarting *itself* for an update
or health recovery. The self-restart announces itself with a short-lived temp-dir
marker (`mark_self_restart` / `consume_self_restart_marker`, mirroring the
rotation marker of #18 and freshness-capped so a crashed mark cannot force a
later user relaunch to replace instead of focus); `updater_install` marks before
the installer hand-off / `app.restart`, and `health_restart_app` before its
`app.restart`. On Windows the updater's installer closes the old process before
relaunching, so the replacement finds nothing to kill and boots cleanly; the
marker exists for the Linux/`app.restart` path, where the old process is still
dying as the new one starts and must be taken over rather than deferred to.

**Invariant to keep**: **kill-and-replace and single-instance handoff are
mutually exclusive, and a plain relaunch must forward, never replace.** Only a
self-initiated restart may take over a running copy, and it has to say so - a
launch that unconditionally kills the previous instance makes every focus/forward
mechanism downstream of it unreachable, no matter how correct that mechanism is
in isolation. Shipped in 0.3.4.

## #30 - The account password was sent to Supabase and also derived the encryption key

**Symptom.** None a user would see, which is what made it dangerous. The docs promised
that the password never left the device and that the server held nothing that could
open the data. Neither was true. One secret, the account password, did two jobs: it was
sent in plaintext (inside TLS) to Supabase Auth on every sign-in, sign-up and password
change (`supabase.rs` `sign_in_password`, `sign_up`, `update_password`), and the same
string was fed to Argon2id on the device to derive the key that unwraps the User Master
Key (`crypto.rs` `derive_kek`, called from `finalize_session`).

**Cause.** The envelope model was designed as if Supabase Auth were a separate party
from the sync backend, and it is not: the backend's tables live in the same Supabase
Postgres as `auth.users`. Whoever holds that database holds `bcrypt(password)`,
`kdf_salt` and `pw_wrapped_umk` in one dump. bcrypt is orders of magnitude cheaper to
guess against than the 64 MB Argon2id the design relied on, so the memory-hard KDF was
bypassed for any guessable password: crack the bcrypt hash, run Argon2id once on the
match, unwrap the UMK, read every clip and note. The same shortcut was open to anyone
who could read sign-in traffic to Supabase: the project owner, Supabase itself, a
compromised Supabase account, a TLS-terminating proxy. The recovery code, the device
wraps and the space keys were not affected; the sync backend never received the
password.

**Fix.** The password is stretched once with Argon2id, salted with the normalized email
address so the result exists before sign-in, and split with HKDF-SHA256 into two
independent halves. The *auth key* is what Supabase receives as the account "password"
everywhere the raw password used to go. The *KEK* is bound to the account's `kdf_salt`
and wraps the UMK under a new AAD, `umk-envelope-v2`. Cracking the auth key's bcrypt
hash now costs a full Argon2id run per guess and yields only the ability to sign in.

Existing accounts migrate on their next sign-in with no server change and no
re-encryption: sign-in with the auth key is refused, the client retries once with the
raw password, opens the old envelope with the legacy KEK, re-wraps the same UMK under
the new one, and only then replaces the Supabase credential. Envelope first, credential
second, so a failure between the two leaves the old sign-in working and the next
attempt finishes the job. The Google path does the same when it finds an old envelope.
Update 2026-12-23: the raw-password retry is gone, because a server could refuse the auth key
to be handed the password. An account that never migrated needs a password reset.
The exact derivation is the backend doc's, section 7.1.

What the fix cannot undo: a database backup taken before an account migrated still
holds the bcrypt hash of its raw password. Migration replaces the live hash, not the
history, so a weak password that was set before the fix is only truly protected by
changing it.

---

## #31 - A new PC lost its whole history on the first restart, and signing in again never brought it back

**Symptom.** Reported 2026-09-29, on a fresh install on a second Windows PC signed in on
Realtime. Before any restart, the layout slider sat on tiles while the list rendered in
2 columns. After a quit and restart, the clipboard history (1,445 synced entries) and the
Spaces feed were empty, while the Spaces and Account screens still showed item counts.
Signing out and in, and restarting again, brought nothing back. The same account on the
first PC still had everything. This is the third history-loss incident. The first two,
#32 and #33, sit below it because they were written up later.

The counts were the trap. Spaces counts come from this device's `id_map.json` share
records and the Account numbers from the server, while the feed is the local entries
that those records name. So both screens said the data existed while nothing was in
memory. The affected PC's app data folder had no `history.bin` and no
`pinned_entries.bin` at all, a `settings.json` with no `keep_history` key, and an
`id_map.json` listing 1,445 clipboard entries.

**Cause.** Three faults, each enough on its own to lose or keep out the history.

*Nothing unsaved was ever written.* `keep_history`, the setting then labelled
`Keep history across app restarts`, defaulted to off, in `lib.rs`
(`bool_setting(.., "keep_history", false)` and the `AppState` init) and in
`SettingsScreen.tsx`. With it off, `flush_dirty_stores` skipped the history block and
`auto_save_history` did not even set `history_dirty`, so nothing was written: not
`history.bin`, and not `pinned_entries.bin` for a pin change either (only group changes
wrote it, through `save_after_group_change`). Startup with it off read only
`pinned_entries.bin` (`load_saved_from_file`). A quit lost everything the session had
pulled.

*Sync never downloaded it again.* A pull asks only for rows newer than
`last_server_ts`, the limit #7 already met. The cursor and `id_map.json` persist whatever
Keep history says, so after the restart this device's record listed 1,445 entries it no
longer held. Sign-out reset neither, and `finalize_session` calls
`reset_for_new_account` only when a *different* account signs in, so signing back in
kept the cursor. A pull from zero would still have skipped most rows: `merge_pulled`
drops rows stamped with this device's id, and the backend stamps the last writer. The one
full sweep, `backfill_pull`, ran only for spaces this user does not own.

*The new PC overwrote the account's settings.* Nothing pulled settings at sign-in; the
only pull was the `settings:updated` socket event. The first push (`push_settings`) sent
a whole blob built from this PC's `settings.json` plus React's localStorage values,
where an unset key went as `""` (`localStorage.getItem("sc-layout") ?? ""` in
`App.tsx`), stamped with the current time. The backend keeps the newest whole blob, so a
fresh PC replaced the account's settings, and `keep_history: true` from the first PC
could never arrive. Applying the blob back stored `""` as the layout.
`useLayoutTransition` kept it, since only `null` fell back to the default; the Topbar
slider fell through to the tiles position and `ClipboardScreen` fell through to the list
branch, which is 2 columns. `sync_pull_settings` also wrote `settings.json` without
updating the in-memory flags.

**Also found, same class.** Each one dropped or hid data the user expected to keep:

- `MAX_HISTORY` made every `push` drop unsaved entries past the newest 100, synced ones
  included, with no sign.
- With Keep history on, a new OS boot (`GetTickCount64` against `boot_id.txt`, 5 s
  tolerance) ran `clear()` and kept only pinned and Saved entries. A clock step read as a
  reboot did the same.
- `save_all_to_file` deleted every file in `images/` and every folder in
  `received-files/` that no in-memory entry named, so a save from a store that was short
  of entries deleted the files of the ones it lacked.
- `health::load_state` refreshed `.bak` from any file that parsed, however small, so a
  loss replaced its own backup on the next launch.
- Turning Keep history on called `save_history`, which wrote what memory held over
  `history.bin` and then pruned as above.
- `flush_and_pull` persisted the cursor at once while the merged rows waited up to 2 s
  for the flush timer. A crash in between lost that page for good, since the next pull
  starts after it.
- `updater_install` flushed, drained token rotation for up to `EXIT_DRAIN_MS`, and
  exited. Anything merged during the drain never reached disk.

**Fix.** In three parts.

*Persistence.*

- `history.bin` is the only history file, and
  `ClipboardHistory::save_to_file(path, also_keep)` is its only writer: saved entries
  always, plus every entry `also_keep` names. `flush_dirty_stores(app, mode)` keeps
  every entry with Keep history on and, with it off, the cloud and space entries this
  device's record names (read from disk when sync is off; a record that will not read
  keeps everything). Any `mode` but `Flush::Dirty` forces the last write.
- `Keep history across restarts` and `Auto-save copied entries` default to on, in Rust
  and React, and apply to this PC only. `MAX_HISTORY` and the boot check are gone; the
  4 MiB cap of #22 stays.
- `note_gone` queues a removed entry's file. A save deletes it only after the write
  lands, and never for an id that is live again.
- `load_from_disk` upgrades once. It folds `pinned_entries.bin` into `history.bin` and
  retires it, and when the old build had Keep history off it moves the stale
  `history.bin` to `history.bin.pre-upgrade` instead of loading it.
- `load_state` moves `.bak` to `.bak.prev` when the new file is under a quarter of its
  size, so `.bak` still follows a real Clear all and the big copy stays recoverable by
  hand.
- The cursor moves only after a `flush_dirty_stores`. `flush_for_restart` (flush, drain,
  forced flush) serves both `updater_install` and `health_restart_app`.
- The sealed-leftover adoption from #33 deadlocked when a leftover held new entries,
  because the `match x.lock()` guard lived on into the arm's `x.lock()`. It is now
  `adopt_leftover`, which binds the merge result before the save locks again.

*Restore.* `sweep_locked` walks the account from the start and merges only rows missing
here (`MergeSource::Sweep`). It lifts the same-device skip for those rows only and never
moves the cursor. A sweep is owed (`restore_owed` in `sync_state.json`) after every
sign-in, when a space row arrives before its key, when a blob download does not finish
(`BlobClaim`), and on a space's first key arrival. `restore_if_owed` runs after the
startup pull and on `Refresh` (`sync_now`), and also sweeps when `restore_counts` finds
more rows missing than at the last sweep (`restore_mark`): record entries with no local
copy, or own live rows on the server (`/sync/breakdown`) beyond the own ones held here.
Manual mode waits for `Refresh` or the button. `Restore from cloud` on the Account screen
calls `sync_restore_from_cloud`, which flushes the queue and then sweeps. An install
already hit needs only the update: the sweep runs at the next start, or from that
button.

A restore must never bring back a delete. The sweep skips keys that are queued, in flight
(`restore_keep_out`) or removed this run (`removed_this_run`), and checks again just
before the insert; a blob task drops a download that a removal overtook
(`removed_since`). `spawn_deletes` writes every Delete to the queue (`push_many`) before
any tombstone leaves, and an accepted push drops a queued Delete for the same key
(`supersede_delete`). With no sync client, `forward_deletes` writes a permanent
`local_only` marker (`IdMap::mark_removed_offline`), which blocks the row from merging
back. Restored rows are never pushed, because a live push over a tombstone revives it on
the server.

*Settings.* `start_ws_listener` ends with `schedule_settings_sync`, and every
`sync_settings` round starts with a GET, so at sign-in and session restore the account's
values land before any push. `merge_settings` is a three-way merge against
`settings_base`, this PC's values at its last round: a key changed here keeps this PC's
value, every other key takes the account's, and the round pushes only when the result
differs from the server. Applied values reach `settings.json` and the in-memory flags
(`setting_flag`). `is_unset` stops `null`, `""`, `"[]"` and `"{}"` from roaming in
either direction. `keep_history` and `autosave` pass through the blob untouched
(`NO_LONGER_ROAMING`). React checks each stored value (`ROAMING_STORAGE`,
`isClipboardLayout`, `isSortMode`, the allowed list in `useLayoutTransition`) and removes
an invalid one at load, so `""` reads as the default.

**How a regression is caught.**

- `clipboard/history.rs`: `history_has_no_entry_cap`,
  `clear_returns_what_it_dropped_and_keeps_saved`, `saved_entries_are_always_written`,
  `also_keep_names_extra_entries`, `a_save_deletes_files_only_for_removed_entries`,
  `a_removed_then_restored_entry_keeps_its_file`,
  `a_refused_save_keeps_the_file_delete_pending`,
  `a_deleted_entry_stays_deleted_after_restart`,
  `upgrade_with_keep_on_folds_both_files_and_retires_pinned_entries_bin`,
  `upgrade_with_keep_off_ignores_a_stale_history_bin`,
  `an_unreadable_legacy_file_upgrades_once`, `after_upgrade_only_history_bin_is_read`.
- `health.rs`: `a_far_smaller_good_file_sets_the_old_backup_aside`,
  `a_similar_size_file_just_refreshes_the_backup`.
- `sync/mod.rs`: `a_sweep_never_touches_a_local_copy`,
  `a_sweep_skips_queued_and_in_flight_keys`, `a_sweep_skips_what_was_removed_this_run`,
  `a_download_started_before_a_removal_is_dropped`,
  `a_removal_before_a_download_started_does_not_block_a_reshare`, `owed_always_sweeps`,
  `a_count_above_the_mark_sweeps`, `counts_at_or_below_the_mark_do_not`,
  `an_unknown_gap_never_triggers`.
- `sync/pending_queue.rs`: `a_write_ahead_delete_survives_a_restart`,
  `a_landed_delete_drops_only_its_own_op`, `push_many_keeps_order`,
  `an_accepted_push_supersedes_a_queued_delete_on_disk`.
- `sync/id_map.rs`: `an_offline_delete_blocks_the_row_coming_back`,
  `an_offline_delete_of_a_received_item_keeps_its_author`,
  `an_offline_delete_of_an_unknown_item_writes_nothing`,
  `an_offline_delete_of_a_queued_only_item_is_remembered`,
  `an_offline_marker_survives_pruning`.
- `sync/commands.rs`: `the_first_sync_takes_the_account_values`,
  `only_keys_changed_here_are_pushed`,
  `server_changes_apply_only_to_keys_not_changed_here`,
  `empty_values_are_never_pushed_or_applied`, `a_value_emptied_here_is_not_put_back`,
  `an_absent_key_takes_the_account_value`,
  `keep_history_and_autosave_pass_through_and_never_apply`,
  `nothing_changed_means_merged_equals_server`.
- `sync/sync_state.rs`: `a_new_account_starts_with_a_clean_restore_mark`,
  `a_new_account_clears_the_settings_base`.

`merge_pulled` needs an `AppHandle`, so its wiring is covered only through these seams,
not by a test of its own.

**Known gaps**:

- Two PCs whose settings rounds overlap between the GET and the PUT: the later push
  replaces a blob it never saw. Closing it needs a conditional PUT on the backend.
- A delete that lands between the store dropping its copy and `spawn_deletes`
  registering it can still race a sweep. The window is narrowed, not closed.
- An item deleted while sync is off is hidden on this PC and stays in the cloud and on
  other devices.
- The first launch after the update can bring back entries the old cap or the reboot
  clear dropped, and deletes whose tombstone never left. For a long-time user that can be
  thousands of entries.
- History is unbounded, and every save rewrites all of `history.bin`.

**Invariant to keep**: **"not on this PC" is not "gone".** This is the class that ties
#31, #32 and #33. Each time, the app could not tell "empty" from "failed to fill", and
took the branch that loses data: a busy `settings.json` read as no settings (#32), a
busy state file read as an empty store and an unreadable boot marker read as a reboot
(#33), and a history that was never written read as nothing left to download (#31). So a
default or fallback on any path that decides what to keep has to fall to keep. The cursor
and `id_map.json` record what this device *pulled*, never what it *holds*. A device that
holds less than its record says goes back to the server for the rest. Only a recorded
delete removes anything.

---

## #32 - A briefly locked settings file reset every preference, and history with it

**Symptom.** Fixed 2026-08-18 in `1f7e33c`, shipped in 0.1.8, and recorded late, after
#31. The first of three history-loss incidents; see #31 for the class. On some launches
the app came up with default preferences: only pinned and Saved entries in the
clipboard history, and the sign-in screen for a user who was signed in. Now and then
every preference was gone for good.

**Cause.** Every reader of `settings.json` treated a failed read as a missing file. On
Windows a scanner or the search indexer can hold a short-lived handle on a file that was
just replaced atomically, the same sharing violation the write path in `health.rs`
already retried around.

- `read_bool_setting` in `lib.rs` called `read_to_string(path).ok()` once per flag, nine
  reads per startup, and any refusal gave the default. `keep_history` defaulted to off, so
  that launch loaded only `pinned_entries.bin` and wrote no history at all.
- `SyncConfig` loading fell back to its defaults the same way, reporting sync as off, so
  the sign-in screen came up with no retry until the next launch.
- `set_setting` read the whole file with `.unwrap_or_default()` before writing it back.
  A refused read at that moment wrote a file holding only the changed key, which erased
  every other preference, `sync_enabled` and `keep_history` included, for every later
  launch.

**Fix.** `settings_file::read_map` is the one reader. It retries a refused read 3 times,
40 ms apart, and returns `ReadError::Absent`, `Unreadable` or `Malformed`, so a caller
can tell no file from a fault. Startup reads the file once for every flag (`bool_setting`
over one map). `set_setting` refuses to write over a file it could not read, and
`get_setting` and `SyncConfig` record the fault instead of passing it off as defaults.
Each fault goes to `crash.log` through the new `health::note`, because the release build
is a Windows GUI app and `eprintln!` goes nowhere. No test was added with the fix.

**Not fixed then.** A file that stays unreadable still leaves every flag at its default
for that launch, and the `keep_history` default was still off, so that fallback still
lost history. #31 changed the default to on, so an unreadable file now keeps it.

**Invariant to keep**: **a file that will not open is not a file that is not there.**
Only `NotFound` may mean "no settings"; every other failure is a fault that must not be
acted on as an empty state, and above all not written back. The wider rule is #31's.

---

## #33 - A briefly locked state file read as empty, and a blank history was saved over it

**Symptom.** Fixed 2026-08-19 in `059e6f0`, shipped in 0.1.12, and recorded late, after
#31. The second of three history-loss incidents, a day after #32; see #31 for the class.
After an ordinary restart the clipboard history came up empty, and it stayed empty,
because the file on disk now held the empty history too. Separately, with Keep history
on, an ordinary restart could drop every unsaved entry as if the PC had rebooted.

**Cause.** Two reads that could not tell failure from absence.

- `load_entries_binary` in `history.rs`, and the notes and notification loaders beside
  it, read their file once. An antivirus or indexer handle made that read fail, the error
  was discarded, and the store came up empty, which looks exactly like a store that really
  is empty. The next flush (`save_all_to_file`) wrote that empty store over the file, and
  the same save deleted every file in `images/`, since no entry named one any more.
- The boot marker `boot_id.txt` was read with `.ok()` and `unwrap_or(0)`. A marker that
  would not read gave a previous boot of 0, so `same_boot` came out false and startup
  took the new-boot branch, which loads history and runs `clear()`, keeping only pinned
  and Saved entries.
- Nothing flushed on the way out, so whatever changed in the last flush interval before a
  quit (up to 2 s) was lost.

**Fix.** `health::read_state` retries a refused read (3 attempts, 40 ms apart) and keeps
absent (`Ok(None)`) apart from unreadable (`Err`). `health::load_state` is the shared
read contract: a good parse refreshes `<name>.bak`; a file that exists but will not read
or parse is sealed for the session (`seal`) and its `.bak` copy is shown instead. A sealed
path's writes go to `<name>.sealed.quarantine`, never over the file, and the next launch
folds them back in by id (`merge_leftover`) once the file reads. The app says
`Could not read your clipboard history file. It is safe on disk and untouched. Restart the app to try again.`
An unreadable boot marker now keeps history. `flush_dirty_stores` became the single flush,
run by the timer, on `RunEvent::Exit`, and before `health_restart_app` and
`updater_install` restart.

**How a regression is caught.** `health.rs`:
`a_sealed_path_is_never_overwritten_but_still_quarantines`,
`load_state_falls_back_to_the_last_known_good_copy`,
`read_state_separates_absent_from_unreadable`.

**Not fixed then.** #31 found what this fix left: `load_state` refreshed `.bak` from any
file that parsed, however small; the leftover adoption could deadlock; the exit flush
still skipped history with Keep history off; the update path exited before rows merged
during its drain were written; and a real reboot still cleared unsaved entries.

**Invariant to keep**: **an empty store is a fact only if its read succeeded.** A store
that failed to fill must never be written back as if it were the user's data, and every
destructive decision taken at startup (clear, prune, overwrite) has to check that the
load it rests on really happened. The wider rule is #31's.

---

## #34 - The identifier rename reset every on-screen preference

**Symptom.** Shipped in v0.3.8 (2026-09-21), fixed 2026-09-29, not yet released. On
Windows, the first launch after updating from v0.3.7 or earlier came up with its
on-screen preferences at their defaults. The theme followed the system again, the
clipboard and notes layouts, sort orders, filters and pane widths were reset, group
colors were gone, and so was any group no entry used. History, notes, settings and
sign-in all carried over, so only what React keeps in `localStorage` was lost.

**Cause.** v0.3.8 renamed the bundle identifier from `com.spect.orange-copy-paste` to
`io.github.notrover.orange-copy-paste`. `migrate_legacy_app_data` copied the old
`{app_data}` folder (roaming `%APPDATA%`) forward, but WebView2 keeps its profile under
`%LOCALAPPDATA%\<identifier>\EBWebView\`, also keyed by the identifier. Nothing copied
it, so the renamed build opened an empty profile, and `localStorage` with it. Copying
it inside `setup` would have been too late: tauri builds the `tauri.conf.json` windows,
and WebView2 creates the profile, before the `setup` hook runs.

**Fix.** `migrate_legacy_webview_storage` in `lib.rs` runs in `run()` before the tauri
Builder. It copies the old profile's `Default\Local Storage` into the new profile, only
while the new one has none, into a staging folder that is renamed into place, so a
failure leaves nothing that looks complete. Both migrations now write their outcome to
`crash.log`. `migrate_legacy_app_data` used `eprintln!`, which a release build drops.
Section 7.3 of `docs/architecture.md` has the details.

**How a regression is caught.** `lib.rs`:
`legacy_webview_storage_is_copied_once_and_never_over_a_store`,
`a_failed_webview_storage_copy_leaves_no_partial_store`.

**Not fixed.** An install that already ran v0.3.8 or later has a new profile, and the
copy never writes over one, so its per-device preferences, such as the notes layout and
sort order, stay reset. The roaming ones (theme, clipboard layout and sort order,
"Number-key paste slots", groups and group colors) came back in v0.3.8 to v0.4.2 only
when another device pushed settings, the one time those builds pulled. For a signed-in
user they come back at this build's first settings round, unless a settings push from
the reset PC got there first: those builds sent `""`, `"[]"` and `"{}"` for every unset
roaming key, so the push wrote the reset over the account, and the user's other PCs on
those builds applied it too. The account then has nothing to bring back. A failed copy
is retried only if the webview did not create its own store in the meantime, which it
usually does on the same launch. On Linux the webview data is keyed by the identifier
too, and it is not covered.

**Invariant to keep**: **anything keyed by the bundle identifier moves with it.** Before
changing the identifier, list every folder and store the old one keys, including the
webview profile, and carry each one before anything opens it.

---

## #35 - Quitting during an upload or download could lose the entry

**Symptom.** Found 2026-09-29, fixed the same day, not yet released. With Keep history
off, an item copied just before a quit, a restart or an update could be missing on the
next launch, from this PC and from the cloud. So could an item that was still arriving
from another device or a space. A file pasted from the app after quitting could fail
because its folder was already gone.

**Cause.** The exit flush keeps what this device's sync record names, and several
moments left an entry named nowhere:

- An upload named its entry only once the server answered, and a quit did not wait for
  it. The entry was in no record, so the exit dropped it, and the upload died with the
  process.
- A queue flush took its ops out of the queue before sending them. A flush that
  overlapped the exit left those keys out of the keep set.
- A text merge added the entry to history before it wrote the id_map row, and a blob
  merge did the same after its download. The keep set was also read before the history
  lock, so a merge could land between the two.
- An `id_map.json` or `sync_pending.json` that would not read loaded as an empty record,
  and the exit then dropped every cloud and space entry, and the next write replaced the
  file.
- The exit deleted a dropped entry's files even while the system clipboard still held
  them.
- A received file re-download emptied the entry's folder before extracting, so a failure
  or a quit half way left a broken tree.
- Settings: a failed `settings.json` write held the `localStorage` values that did land
  out of the base, and a round queued behind another pushed a snapshot taken before that
  round applied its values.
- The restore check ran only when the launch's first flush succeeded, and a sweep's gap
  mark counted its own running downloads as missing, so a later loss of that size never
  triggered a sweep.

**Fix.** A write-ahead record, `sync_pending_work.json`, names an entry before its
transfer touches the network and clears only when the work is done or queued. The keep
set now includes it, the ops a flush holds, shares waiting for a space key and received
items, and it is read under the history lock. Merges write the id_map row first. A quit
or restart stops new sync work, hides the window, shows a toast and waits up to 10 s for
what is running; the rest is re-driven after the next launch's first successful sync. An
unreadable record keeps everything for the session and is never written that session. An
entry whose files the clipboard still holds stays.
Received files extract into a staging folder and are renamed into place, and an entry
whose files are all present is not downloaded again. Section 4.1 (Shutdown), section 4.2
and section 4.6 of `docs/architecture.md` have the details.

**How a regression is caught.** `pending_work.rs`: all five tests. `pending_queue.rs`:
`drained_ops_stay_pending_until_the_settle`, `an_unreadable_queue_file_is_flagged`.
`persist.rs`: `an_unreadable_file_is_flagged_and_never_overwritten`. `id_map.rs`:
`keep_keys_cover_shares_and_received_items`, `an_unreadable_map_is_flagged_not_empty`.
`history.rs`: `an_entry_whose_file_is_on_the_clipboard_is_kept`. `sync/mod.rs`:
`downloads_in_progress_are_not_part_of_the_gap`, `a_re_extract_swaps_the_folder_in_whole`.
`sync/commands.rs`: `a_failed_file_write_keeps_only_the_file_keys_out_of_the_base`,
`a_snapshot_from_before_the_last_round_is_stale`.

**Not fixed.** Work still running after 10 s is cut off; it restarts from the beginning
at the next launch. A forced shutdown or a crash gets no wait at all, only the record. A
received row whose id_map row was lost is rebuilt only when it arrives again through a
merge; until then an unreadable map keeps it, a merely empty one does not. Between the
two renames of a re-extract, the entry's folder is briefly absent.

**Invariant to keep**: **every entry in history is named by something on disk before the
work that could lose it starts.** Write the record first, then act, then clear it; never
the other way round.

## #36 - The copy popup lagged the copy, and toasts outlived their own bar

**Symptom.** Found 2026-11-04, fixed the same day, not yet released. The "Copied" popup
and the desktop notification appeared noticeably after the copy, where they used to be
instant. An in-app toast kept showing after the progress bar under it had run out, for
as long as the app stayed busy.

**Cause.** Two unrelated changes, one on each side of the bridge.

- The watcher showed the popup last, after the history push. Until 0.5.0 a push was a
  memory write and a dirty flag; since the move to sqlite in 0.5.0 (section 7.1 of `docs/architecture.md`) a
  push commits the row, then the "Saved" group, then the sync queue, each a transaction
  under `synchronous = FULL`, so each one waits on an fsync. The popup sat behind all of
  them. Nothing in the popup needs the push: it shows the entry's kind, known before it.
- `ToastNotification` armed its close timer in an effect keyed on `onDismiss`. Every
  parent passes an inline closure, which is a new function on each render, so the effect
  re-ran and the timer restarted on every app re-render, while the bar, a CSS animation
  on an element that never remounts, drained once. The toast then closed only after the
  app had been still for the full duration.

**Fix.** `capture_clipboard_change` shows the notification right after the dedupe
check and before the push, with the history lock released (the popup's window calls hop
to the main thread, which may itself be waiting on the history). The push goes through
`push_if_distinct_with_flag`, since the dedupe and the push are now two lock holds. The
toast reads `onDismiss` through a ref and keys its timer on `duration` alone, so it is
armed once per mount.

**How a regression is caught.** No test; both are timing. The check is by hand in
`tauri dev`: copy something and the popup must show before the card appears in the
list, and a toast must close as its bar ends while the app is doing other work.

**Not fixed.** A copy still waits on the fsyncs before the card shows in the history
list; only the popup moved ahead of them. `synchronous = FULL` stays, by the durability
promise in section 7.1.

**Invariant to keep**: **nothing the user is waiting to see sits behind a disk commit.**
Show first, then write; and a timer that must match a CSS animation is armed once, on
mount, never on a callback identity.

---

## #37 - The paste popup stopped pasting on Windows

**Symptom.** Found 2026-11-06 in 0.5.3, fixed the same day, not yet released. Picking an
entry in the paste popup put it on the clipboard but nothing appeared in the app the user
was in. Focus ended up on one of this app's windows instead. Only with paste toasts on,
which is the default.

**Cause.** A dependency bump, not a change of ours. A paste writes the clipboard, shows
the "Pasted" toast, then sends Ctrl+V 80 ms later to whatever has focus. The toast window
is built with `focused(false)`, and with tao 0.35.3 that held for every show: tao cleared
its "don't focus" marker on a copy of its flags, never on the stored ones, so every
`show()` used `SW_SHOWNOACTIVATE`. tao 0.37.2, which Dependabot brought in on 2026-10-29
(first shipped in 0.5.1), clears the marker for real at the end of window creation, so
every `show()` is `SW_SHOW`, which activates. tao also re-runs that `ShowWindow` on any
flag change to a visible window, so the click-through and always-on-top calls after the
show activated it again. The toast took focus and the Ctrl+V went to it. The same steal
followed every "Copied" toast, taking the keyboard from the app the user had just copied
in.

**Fix.** On Windows the toast is shown by `platform::show_without_focus`, one
`SetWindowPos(HWND_TOPMOST, SWP_SHOWWINDOW | SWP_NOACTIVATE)` that moves, raises and
shows it without activating. Click-through is set just before it; after the first toast
the flag is already set, so the call changes nothing and cannot re-show the window. tao never sees the show and still thinks the window is
hidden, so `hide_popup` also hides it with a plain `ShowWindow(SW_HIDE)`.
`WS_EX_NOACTIVATE` (tauri's `focusable(false)`) was tried in isolation and does not help:
`ShowWindow(SW_SHOW)` activates such a window all the same.

**How a regression is caught.** No test; it needs the real window manager. By hand in
`tauri dev` on Windows: focus a text box in another app, open the paste popup, pick a
text entry. The text must land in the box, the box must still have focus, and the
"Pasted" toast must show and then hide.

**Not fixed.** The startup splash still shows through tao and takes focus when it
appears. That is a different moment and nothing is typed into it.

**Invariant to keep**: **a window that must not take focus never goes through tao's
`show()` on Windows.** And read the changelog of a windowing dependency before bumping
it: the behaviour this app leaned on was a bug upstream fixed.

---

## #38 - The paste popup jumped, scaled and faded before it settled

**Symptom.** Found 2026-11-06, fixed the same day, not yet released. On Windows the paste
popup did not appear in place. It grew taller a frame after it was shown, jumped up when
that pushed it past the bottom of the screen, then scaled and faded in over the window
behind it while the side preview slid in. Frame captures put the popup at rest about
240 ms after the hotkey.

**Cause.** Five things on one open, none of them new code.

- The window is shown at a height the native side computes from a copy of the popup's
  sizing constants (`state/popup_state.rs`), so React does not have to resize it. The
  popup changed its list cap from 8 to 10 rows and its base width from 360 to 388 on
  2026-09-14, and the copy was not updated. Every open was resized 88 px a frame later,
  and the clamp onto the monitor then moved it.
- The container had a 120 ms scale-and-fade entrance animation.
- The render that opens the popup also resets the selection and the tab, and every row
  has `transition: all`, so those resets animated too.
- Windows plays its own fade on a window being shown, which added one half-drawn frame.
- The preview panel's slide-in, meant for its toggle, played on popup opens as well.

**Fix.** The native constants match the popup's again. The entrance animation is gone;
the popup appears in place at full opacity. An `opening` class turns transitions off
for the opening render and its first painted frame, and that render also scrolls the
list back to the top. The slide-in only runs when the toggle opens the panel. On
Windows, `DWMWA_TRANSITIONS_FORCEDISABLED` is set on every popup window when it is
built.

**How a regression is caught.** No test. By hand: open the paste popup near the bottom
of a screen. It must appear once, at its final size and place, and not move or fade.
Capturing frames from the hotkey on is the reliable check; by eye a 30 ms jump is easy
to miss.

**Not fixed.** The popup's first frame still arrives about 100 ms after the hotkey in a
debug build, mostly WebView2 waking a hidden window. Image thumbnails fill in a frame or
two after the rest.

**Invariant to keep**: **a constant mirrored across the bridge changes on both sides in
one commit.** `PastePopup.tsx` and `popup_state.rs` each name the other; update both.

## #39 - Taking out someone else's item read as your own withdrawal after a restart

**Symptom.** Found 2026-12-16. Taking another member's item out of a space left the right
placeholder ("You took this item out of the space", with the author's name). After the
app restarted, the same row read "You stopped sharing this item here", with a "You"
badge and a newer time, as if the item had been the user's own.

**Cause.** A removal is delivered twice: live over the socket, then again by the next
pull, whose cursor has not passed it yet. The first delivery of someone else's item
drops this device's copy with `IdMap::remove_entry`, which also clears the record that it
was received and who wrote it. `drop_space_entry` decides whose item it is from exactly
those two records, so the second delivery found an entry that was neither remote nor
authored by anyone else, took it for one of ours, and overwrote the placeholder with an
own-item marker: no owner, `content_gone: false`, `deleted_at` reset to now.

**Fix.** `drop_space_entry` returns early when the entry is not remote, has no local
copy, and has no `id_map` row. There is nothing left on this device to change, and the
placeholder from the first delivery is kept.

Placeholders already overwritten are repaired once per install, after the first sync
that succeeds (`SyncClient::repair_placeholders_once`, flag `placeholders_repaired`).
A broken one has a shape no correct marker has: it claims the item is ours and still
here, but there is no local copy, no `id_map` row and no item date. The repair walks the
pull pages reading only `removals`, and rewrites each match from the server's record:
the author, who removed it, and the removal time. It does not rewind the cursor, because
that would redeliver every removal and reset the date on placeholders for the user's
own items.

**How a regression is caught.** No test: both paths need a running app. By hand, with
two accounts in a space: as the owner, take out the other member's item, check the
placeholder, restart, and check it reads the same.

**Not fixed.** A repaired placeholder sits at the time of the removal, not where the
item sat: the item's own date went with the local copy, and the server's removal record
does not carry it. One the server no longer has a record for stays as it is.

**Invariant to keep**: **applying a removal is idempotent.** Anything a first delivery
deletes must not change what a second delivery concludes.

## #40 - An item taken out of a space was shared there again

**Symptom.** Found 2026-12-23, by reading the code. Un-share an item from every space, then
pin or edit it: a send rule that matched it put it back in the space. An old private item
that matched a rule was shared the first time it was edited.

**Cause.** The id map kept a list of spaces per item, and an empty list was not stored. "The
user un-shared this" and "nobody decided" were the same missing record, and every push of
an item without a record evaluated the send rules.

**Fix.** Each (item, space) pair has a state: `shared`, `waiting` or `removed`. Send rules run
once, when an item is created on this device, and only if it has no state yet. A push reads
the states and nothing else.

**How a regression is caught.** `a_rule_never_overrides_a_decision` and
`old_share_lists_become_states` in `id_map.rs`. That only the two `on_new_*` hooks run the
rules is not covered by a test.

**Not fixed.** An item un-shared by an older build carries no state, because the record of
it was never written. It stays unshared, since rules no longer look at existing items.

**Invariant to keep**: **a send rule may only decide for an item that is being created.**
Nothing on the update, upload or retry path may evaluate one.

## #41 - A share into a space without a key was never sent

**Symptom.** Found 2026-12-23, by reading the code. Share an item into a space whose key has
not arrived: the card said it was waiting for the key. When the key came, nothing was sent.

**Cause.** The push dropped spaces it had no key for, then wrote the shortened list back as
the item's share record. With one space that list was empty, so the record was deleted, and
the key's arrival found nothing to send.

**Fix.** The share is stored as `waiting`, and a push never removes one. `flush_pending_shares`
sends every item waiting for a space when its key is first held, after a restart too. A space
already `shared` whose key is missing holds the push back instead, because a push that leaves
a space out withdraws the item from it.

**How a regression is caught.** `a_share_without_a_key_waits_across_a_restart_until_it_is_sent`
and `a_plan_holds_for_a_missing_key_and_skips_a_waiting_space` in `id_map.rs`. The key
arriving over the socket needs two accounts and has no test.

**Invariant to keep**: **a push never narrows the share record because of a missing key.**

## #42 - A change the server refused disappeared without a word

**Symptom.** Found 2026-12-23, by reading the code. A queued change refused while the app was
flushing was dropped. The card went back to showing its last synced state, and after a
restart the "not synced" list was empty.

**Cause.** The flush dropped permanently refused ops, and the list of refusals was kept in
memory only. A refused deletion had the opposite fault: any answer counted as success.

**Fix.** The outbox row stays with a stable reason code, in the database. The card shows a
crossed cloud, the Account screen lists the item, and **Try again** or "Upload to cloud"
sends it again. Nothing retries it on its own.

**How a regression is caught.** `a_refused_row_is_kept_with_its_code_and_not_due`,
`a_retry_or_a_new_change_makes_a_refused_row_due_again` and
`a_dismissed_refusal_stays_refused_and_releases_its_item` in `outbox.rs`.

**Invariant to keep**: **an outbox row leaves only when the server has the change, or the item
is gone.**

## #43 - A retry sent old content to an old list of spaces

**Symptom.** Found 2026-12-23, by reading the code. Share an item while offline, un-share it,
reconnect: the first queued push still published it to the space. Edits made offline went up
one by one. Pinning or sharing a note that was already synced never reached the server.

**Cause.** The queue stored finished ciphertext with its spaces and wrapped keys. The note
fault was separate: pinning and sharing leave a note's `updated_at` alone, and the server
drops a push that is not newer than its copy.

**Fix.** `sync_outbox` stores which item and which action, one row per item, and
`push_item` reads content, spaces and keys as it sends. Each change gives the row a new
version, and an answer clears only the version that was sent. A note's push carries the
later of its own time and the time of the change.

**How a regression is caught.** `several_changes_to_one_item_are_one_row`,
`an_answer_for_an_old_version_leaves_the_row`, `the_old_queue_table_becomes_one_row_per_item`
in `outbox.rs`, and `an_item_edited_during_its_push_is_still_due_after_the_answer` in
`sync/mod.rs`. The push itself needs a running app and has no test.

**Not fixed.** An image or file whose upload finished but whose push did not is uploaded again
on the retry. The first copy is given back to the server.

**Invariant to keep**: **nothing that can be read at send time is stored in the outbox.**

## #44 - A removal from one space spoke for the others

**Symptom.** Found 2026-12-23, by reading the code. An item was in two spaces and the owner of
one took it out. A member of both lost the copy, and both feeds showed the placeholder. The
next pull brought the copy back and cleared both placeholders.

**Cause.** One `DeletedMarker` per item held one remover for every space, and
`drop_space_entry` treated leaving one space as leaving all of them. Two more faults sat
beside it. A full pull guessed that the author had done the removal. A received item with no
author on record was taken for the user's own.

**Fix.** A marker keeps removals from other spaces in `earlier`, each with its own remover.
The copy stays while another joined space has it. With no known remover, the placeholder
names nobody.

**How a regression is caught.** `each_space_keeps_who_took_the_item_out_of_it`,
`an_item_back_in_one_space_keeps_the_placeholder_in_the_other` in `id_map.rs`, and
`an_item_stays_while_another_space_of_ours_has_it` in `sync/mod.rs`. `drop_space_entry`
itself needs a running app and has no test.

**Invariant to keep**: **a placeholder names a remover only when the removal did, and only for
the space it was about.**

## #45 - An answer that came late undid a newer one

**Symptom.** Found 2026-12-23 by repeating the three-account test, in 1 to 4 of 40 runs each.
Only the first also affects released versions. The others need format 3, which is off.

- After joining two spaces at once, one got no live updates until the next connect.
- Sync stopped with the "older security data" message although nothing was wrong.
- A note edited right after it was sent went back to its older text, and the edit moved to a
  "conflicting copy".

**Cause.** Two requests overlapped, and the one that started first finished last. The server
replaced a socket's channels with an older list of spaces. The app compared an old answer
about pins or settings with a newer revision it already held. In the third case a pull
returned the app's own push before the push was answered, and the app merged it as another
device's change.

**Fix.** The server numbers each reading of a user's spaces and ignores an older one. The app
holds `turn` from asking for pins, settings or member lists until the answer is taken in, and
runs one `reconcile_spaces` at a time. `take_as_answer` in `signed_sync.rs` treats a pulled
row with the same signed record as a waiting push as the answer to that push.

**How a regression is caught.** `test_an_older_reading_of_the_spaces_does_not_undo_a_newer_one`
in the backend, `a_late_answer_does_not_stop_syncing` in `signed_sync.rs`, and the restart step
of `live_signed_sync_three_accounts`. The lock on `reconcile_spaces` has no test of its own.

**Invariant to keep**: **an older answer never undoes a newer one.**

## #46 - A space could not be read until its owner came online

**Symptom.** Somebody left a space while the owner's app was closed. Any member who restarted
after that saw "Waiting for this space's key", and so did a new member, until the owner's app
next ran. Affects released versions. Signed sharing never had it.

**Cause.** The server cleared the members' wrapped keys at the departure, to make the owner's
app send a new one. A wrapped key is the only copy that survives a restart. Members who still
had the key in memory did not pass it on while a new one was owed.

**Fix.** `require_rekey` in the backend only sets `rekey_requested_at`. The old wraps go when the
owner's new key arrives. Until then any member hands the current key to whoever has none. The
request names the key, so a member cannot store the old one after the owner replaced it.

**How a regression is caught.** `live_key_while_the_owner_is_away` in
`signed_sync_live_tests.rs`, and
`test_a_departure_leaves_the_others_their_key_until_the_owner_replaces_it` in the backend.

**Invariant to keep**: **a key a member can use is never taken away before its replacement is
there.**

## #47 - The account move never finished

**Symptom.** After signed sharing was turned on, an account with rows from the first versions
kept moving. The app read the whole account again after every pull. No item was harmed.
Affects 0.7.0.

**Cause.** Those rows have ids like `161`, from before ids were UUIDs. Format 3 cannot hold
such an id, so the move counted them as items that have to wait, and it ends only when none do.

**Fix.** `old_rows` in `account_move.rs` leaves them out and counts them with the rows nobody
can open. Every pull already refuses them.

**How a regression is caught.** `a_row_with_an_old_number_for_an_id_does_not_hold_up_the_move`
in `account_move.rs`.

**Invariant to keep**: **an item may only make the move wait for something that can still
happen.**

## #48 - The app went on saying storage was full after room was made

**Symptom.** On an account with full storage, the move stopped at the pictures and files. New
pictures were refused with "Cloud storage is full" although there was room again. Affects 0.7.0.

**Cause.** After a refusal the app remembers that nothing is left and stops asking the server.
Moving a small picture frees its old file, but the move did not clear that memory.

**Fix.** `account_move.rs` forgets the figure at the start of every walk and after each moved row
that had a file. It walks again while something moved, since that may have made room.

**How a regression is caught.** `live_account_move` in `signed_sync_live_tests.rs` moves an
account whose pictures nearly fill its storage.

**Invariant to keep**: **whatever frees storage also clears the remembered figure.**

## #49 - Signing out and back in listed the computer twice

**Symptom.** After signing out and in again, the Devices list showed this computer twice: one
row offline for good and one online.

**Cause.** The server knows a device by its public key. Signing out deletes the private half from
the keychain, but the row stayed on the server. The next sign-in made a new key, so the server
added a second row.

**Fix.** `sign_out` in `sync/mod.rs` removes this device's row before it forgets the session. It
waits five seconds at most. If the server cannot be reached the row stays, and can be removed
from another device or after the next sign-in.

**How a regression is caught.** `live_signing_out_removes_the_device` in
`signed_sync_live_tests.rs`.

**Invariant to keep**: **a device key and its row on the server go together.**

## #50 - The Account screen kept showing an old device list

**Symptom.** A device removed or signed in elsewhere did not change the Devices list. The refresh
button did not help either; leaving the screen and coming back did. The storage bar, the last sync
time and a sign-out made from another device lagged in the same way.

**Cause.** The server announces `device:revoked` to every device, but the app only acted on its
own. Each place that reloaded the screen had its own list of what to read, and the refresh button's
list left the devices out.

**Fix.** `ws_listener.rs` emits `sync:devices-changed`. `AccountScreen.tsx` has one
`refreshAccount`, used by every reload, and one `clearAccount`, used by every way out of the
account. It listens for the sync and sign-out events.

**How a regression is caught.** By hand: with the Account screen open, remove a device and sign one
in from another computer.

**Invariant to keep**: **every reload of the Account screen reads all of it.**

## #51 - The account card and the Account screen showed different counts

**Symptom.** Storage read 99% on the sidebar card and 100% on the Account screen. The Cloud bar
said 1742 items beside "1,743 rows used". The Clipboard row said "2723 of them synced from this
device" under a total of 1740.

**Cause.** Three separate ones.

- Each place rounded the share by its own rule.
- The limits and the breakdown by kind were two reads with two ages, one minute and five. The
  Account screen counted again when the number of synced items changed, so an item going from
  waiting to synced did not trigger it.
- The "of them" line counted every item this device has a sync state for. That includes what other
  members shared into a group, which the server counts on their account.

**Fix.** `readUsage` in `reads.ts` reads both answers and keeps them as one value, and
`usagePercent` in `types.ts` is the only rounding. The line now counts the account's own synced
items that this device holds, and says so. The screen counts again when any sync state changes.

**How a regression is caught.** By hand: with items shared by someone else in a group, no "of
them" figure is above its total, and the card and the screen show the same percentages.

**Invariant to keep**: **a count from this device's sync record leaves out what other members
wrote before it stands beside a count from the server.**
