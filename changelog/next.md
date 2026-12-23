<!--
  Draft the next release's notes in changelog/next.md, with /update-changelog or by
  hand. Start with one or two plain sentences about what the release is for, then fill
  only the sections that apply and delete the empty ones.

  Rules (New / Improved / Fixed ship to users):
  - Substance is the point. One to three sentences per entry: what changed and why it
    helps the user. Not a one-line paraphrase of the commit subject.
  - Give every distinct user-facing change its own entry. Do not collapse a release
    into four lines; bigger releases get fuller notes.
  - Present tense, user perspective. End with a period. Describe the visible effect,
    not the code. No jargon, file names, or internal detail.
  - ASCII punctuation only. No em dashes, curly quotes, or the section sign. Write two
    sentences rather than joining with a dash.
  - feat -> New, perf or a refinement -> Improved, fix -> Fixed.

  Internal work (backend, MCP plumbing, refactors, CI, docs, dependency bumps) goes under
  ### Internal. It is KEPT here for the record but NOT shown to users: the release
  workflow drops the Internal section when it publishes the notes.

  On release the workflow publishes New/Improved/Fixed (minus this comment, the Internal
  section, and any empty section), then moves this file to
  changelog/<version>-<bump>-<channel>.md and opens a fresh next.md. An empty user-facing
  set fails a real release on purpose.
-->

This release makes sync and spaces more reliable. Edits made on two devices no longer overwrite each other, and changes made offline arrive as you left them.

### Improved
- The app reconnects in about a second after a short network drop. It used to wait at least five.
- Many changes at once upload faster, because they travel together instead of one by one.
- Connections to the server now use a key exchange designed to withstand future quantum computers, when the server supports it.
- The Account screen shows your plan if you are on a paid one.
- Your password never leaves your computer, not even for an account from an old version. If you have not signed in for a long time and your password is refused, use Forgot? and your recovery code to set a new one.

### Fixed
- Editing the same note on two devices no longer loses text. If both changed the text, the note keeps the version that reached the cloud first and yours is saved as a new note named "(conflicting copy)". A pin on one device and a group on the other are both kept.
- A note you edited stays if another device deleted it before your edit synced.
- An open note shows changes from your other devices as they arrive. Before, your next edit put the old text back.
- Each space now remembers who took an item out of it. Before, an owner removing an item from one space could remove it from your other shared spaces too, and the line left in its place could be wrong or go missing.
- After months offline, items you deleted on another device, or other people removed from a space, disappear from this device too. Anything you wrote here and had not synced stays.
- When someone leaves a space, everyone else can still read it after a restart, and new members can join it, even while the owner is offline. Before, they had to wait for the owner's app to open.
- A group you pick in the copy popup counts for a space's rules. A group you add later still does not share the item, and the rules screen now says so.
- An item you take out of a space stays out. Send rules now look at an item once, when it is created on this device, so editing or pinning it later never shares it.
- Items shared to a space before its key arrives are sent once the key is there, even if you restarted the app in between.
- An item the server refuses is marked on its card, and the Account screen says why. The list is still there after a restart, and Try again sends the items again. Before, some of these changes were lost without a message.
- Changes made offline go out as they are when you reconnect. An item you shared and then took out again while offline is no longer published first.
- Pinning, grouping or sharing a note that is already synced now reaches your other devices.

### Internal
- Signed sharing (encryption format 3) is in the app and off until the server's `v3_enabled` setting is on: signed items and member lists, security codes, and the move of existing accounts.
- Pushes carry a trace id, the version they started from, and up to `push_batch` items. Received items answer with receipts.
- Size limits and the batch size come from the server, within ranges fixed in the app. A suspended account stops syncing and keeps its session and local data.
- `tests/degraded_mode.rs` tests the database store. An ignored test runs the sync client against a local backend.
- The sync queue is now an outbox table with one row per item, and shares have a state per space. Existing installs upgrade on first start.
