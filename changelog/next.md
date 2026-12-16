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

You can now choose the copy and paste shortcuts, turn either popup off, and keep passwords and tokens as secrets that stay hidden until you ask to see them.

### New

- Change the copy and quick paste shortcuts in Settings, under Popups. Click the keys, press the new combo, and it takes effect at once. If another app already uses that combo, the old shortcut stays and Settings tells you.
- Turn the copy popup off to save with the copy shortcut without a popup. Turn the quick paste popup off to free its shortcut for other apps.
- On the Spaces screen, **Share new items out** carries a small cloud: a space's send rule applies to new copies on all your signed-in devices.
- Mark any text item as a secret from its menu, or press K in the copy popup. A secret shows as grey bars on every screen. Click the bars or Show to see the text and Hide to cover it again, or hold either one to peek. You can still copy and paste it without showing it.
- Copies from a password manager are kept as secrets. To keep them out of your history instead, turn off **Keep password manager copies** in Settings, under History.
- Long tokens of a known kind show their prefix and last four characters, so you can tell them apart without showing them. The app knows over 80 formats, from GitHub, OpenAI, AWS, Stripe, Slack and many more.
- In quick paste, hold Alt to see the secret on the selected row.
- A **Secrets** filter on the clipboard screen lists only your secrets.
- Search finds a secret by what it hides, not only by its name. The text stays hidden: the card says **Matches the hidden text** instead. This works in quick paste too.
- Search highlights what it matched on the clipboard cards, in an opened item, and in the notes list and the open note. When the match is further into a long item, its card shows the part around it.
- Name a secret so you know which one it is: double-click its name on the card, or right-click it and choose **Rename**.
- Add your own token formats, or switch off built-in ones, in Settings under History, **Token formats**. A secret that starts with one of the prefixes shows what kind of token it is and its last 4 characters. The list syncs to your other devices.
- Pick an icon and color for a space you own: click its icon at the top of the space's settings. Choose from 52 icons and 24 colors. Everyone in the space sees your choice.
- The list of spaces shows who else is in each one as small faces, with a green dot on whoever is online, and a crown on the spaces you own.

### Improved

- The Popups section sits near the top of Settings, under General.
- On the Spaces screen, the title sits in the middle of the window's title bar, which gives the list of spaces more room.
- Your picture at the bottom of the sidebar now shows the connection: a green ring when connected, blue while syncing, amber when the server can't be reached. Hover over it to see how fast the server answers each of your devices, when you last synced, which devices are online, and how much cloud space you use.
- When the sync server can't be reached, a bar under the title bar says so and offers Retry. It stays away while everything works.
- Each space shows an icon on a color instead of the first two letters of its name.
- The Shortcuts screen, the startup tips and the empty clipboard screen show your shortcuts as you set them.
- Window, notification and view settings now stay on the device where you set them. Close to system tray, Start minimized, the in-app popup and its copy and paste checkboxes, the clipboard layout and sort, and the number of paste slots no longer change on your other devices. Each device keeps the values it has today. Your groups, their colors and each space's send rule still sync.
- Tooltips are easier to read, with brighter text and a clearer edge.
- Developer options times the server the same way as the sidebar card, so the two latency figures agree.

### Fixed

- Taking another member's item out of a space no longer turns into "You stopped sharing this item here" after a restart. The placeholder keeps saying you took it out, and placeholders already rewritten this way are repaired once.

### Internal

- Secret names: new entry_set_label command sets the existing label field (sealed with the row, synced in the entry metadata). entry_reveal is now async and reads history off the main thread; the hold-to-peek threshold went from 220 to 450 ms so a slow click no longer reads as a peek.
- Secret search: new secret_search command returns only the ids of secrets whose hidden text contains the query; the text never crosses IPC. Highlighting uses the CSS Custom Highlight API (useSearchHighlight), so it paints over plain text, sanitised HTML previews and the notes editor without touching their DOM.
- Token formats: the secret_formats setting (custom prefixes plus switched-off built-ins) roams in the settings blob; Rust keeps the list in force in a cache, longest prefix first, and windows re-read history on clipboard:secret-formats-changed.
- Secret entries: the reserved "Secret" group, hidden in IPC by a hand-written ClipboardEntry serializer, text only through entry_reveal. Copy, paste and bulk copy write secrets marked private on the OS clipboard. Send rules skip secrets, and their rows are always sealed (a secrets_key in the keychain when encryption at rest is off).
- Password-manager hints (Windows exclusion formats, macOS ConcealedType and TransientType, KDE's passwordManagerHint) are read on each capture; the setting keep_password_manager_copies is per device.
- Space icon and color: two nullable keys on spaces (migration 0021), set by the owner through PATCH /spaces/{id}, announced with space:updated. Needs the backend deploy and the migration applied before the picker works; an older backend ignores the fields.
- Popup shortcuts are registered from settings.json at startup and re-registered at runtime through new hotkeys_* commands; they stay per device.
- On Windows, the simulated copy and paste also release a held Alt or Windows key.
- Settings sync narrowed to group_names, group_colors and space_send_filters; the rest joined NO_LONGER_ROAMING (blob keeps them for older builds, never applied).
- Connection status: new sync_reconnect and sync_ping commands; ping is the faster of two /internal/healthz calls on sync's warm connection pool. Per-device ping reads rtt_ms from GET /auth/devices, which the backend times from the socket ping and pong (backend #57).
- Dependencies: sha2 0.11 with hkdf 0.13, x25519-dalek 3, parking_lot 0.13, dirs 7, zip 9 and cookie 0.18.4 (clears the zip and cookie security alerts), tiptap 3.33, react 19.3, vite 8.3.8. A known-answer test pins every key derivation to its pre-bump bytes, and a new test covers zip-slip on extract.
- Bug #39: drop_space_entry skips an entry with no local copy and no id_map row; a one-shot repair rebuilds overwritten placeholders from the server's removal records.
