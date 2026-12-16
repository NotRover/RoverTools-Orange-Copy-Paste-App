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
- Mark any text item as a secret from its menu, or press K in the copy popup. A secret shows as dots on every screen. Click Show to see the text and Hide to cover it again, or hold Show to peek. You can still copy and paste it without showing it.
- Copies from a password manager are kept as secrets. To keep them out of your history instead, turn off **Keep password manager copies** in Settings, under History.
- Long tokens of a known kind, such as GitHub or Stripe keys, show their prefix and last four characters, so you can tell them apart without showing them.
- In quick paste, hold Alt to see the secret on the selected row.
- A **Secrets** filter on the clipboard screen lists only your secrets.
- Pick an icon and color for a space you own: click its icon at the top of the space's settings. Everyone in the space sees your choice.

### Improved

- The Popups section sits near the top of Settings, under General.
- Each space shows an icon on a color instead of the first two letters of its name.
- The Shortcuts screen, the startup tips and the empty clipboard screen show your shortcuts as you set them.

- Window, notification and view settings now stay on the device where you set them. Close to system tray, Start minimized, the in-app popup and its copy and paste checkboxes, the clipboard layout and sort, and the number of paste slots no longer change on your other devices. Each device keeps the values it has today. Your groups, their colors and each space's send rule still sync.

### Fixed

### Internal

- Secret entries: the reserved "Secret" group, hidden in IPC by a hand-written ClipboardEntry serializer, text only through entry_reveal. Copy, paste and bulk copy write secrets marked private on the OS clipboard. Send rules skip secrets, and their rows are always sealed (a secrets_key in the keychain when encryption at rest is off).
- Password-manager hints (Windows exclusion formats, macOS ConcealedType and TransientType, KDE's passwordManagerHint) are read on each capture; the setting keep_password_manager_copies is per device.

- Space icon and color: two nullable keys on spaces (migration 0021), set by the owner through PATCH /spaces/{id}, announced with space:updated. Needs the backend deploy and the migration applied before the picker works; an older backend ignores the fields.
- Popup shortcuts are registered from settings.json at startup and re-registered at runtime through new hotkeys_* commands; they stay per device.
- On Windows, the simulated copy and paste also release a held Alt or Windows key.
- Settings sync narrowed to group_names, group_colors and space_send_filters; the rest joined NO_LONGER_ROAMING (blob keeps them for older builds, never applied).
