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
Orange Copy Paste 1.0 has a new look on every screen, a picture guide to its features, and a new installer for Windows.

### New
- Every screen, popup and menu is redesigned in one Material style, in both the dark and light theme. Your items, notes, groups and settings stay as they are.
- A picture guide takes the place of the Shortcuts screen. It has 11 topics with simple steps, from copying your first item to sharing with a group.
- On Windows, the app has its own setup window. Install with one click, or choose folders for the app, your data and the logs first.
- Move your data folder or log folder at any time in Settings, under **Privacy and data**. The app copies everything to the new folder and restarts.
- Choose how the popups look in Settings, under **Popups**. The copy popup has four layouts and the paste popup has three, each with a live preview.
- Turn off **Keyboard controls** in Settings if you do not want the popups to react to keys.
- **Detect secrets and keys automatically** now has one switch in Settings, so you can turn it off for all formats at once.
- Under **Not synced** on the Account screen, you can see and open each item that did not sync, grouped by the reason.
- Long lists have a **Back to top** button.
- Entries have a small delete button that shows when you point at them, as notes do.

### Improved
- Cards fit what they hold: links show the site and full address, code has its own box, files are listed in rows, and pictures have a thin even edge.
- The entry that is on your clipboard has a thin orange edge.
- The filter panel has clearer choices, such as **In cloud** and **Not in cloud**, and the item count follows your filters and search.
- Labels show as color tiles with their item count, and you set the name, color and icon in one place.
- The note editor shows all its tools as buttons, and its full screen keeps the text in a centered column that is easier to read.
- Checklists, tables, callouts, quotes and code in notes look the same on the card and in the editor.
- The Groups screen has search and quick filters, and you create or join a group right in the list.
- A group's feed is now in the order items were shared. Point at a time to see when an item was copied and when it was shared.
- The Account screen shows your storage, a chart of your items by type, and your devices on one page.
- Cloud sync has one automatic switch in place of the realtime and manual choice.
- Settings are split into six short pages with a search.
- Notifications stay unread until you mark them as read. Opening the panel no longer clears them.
- The short messages that pop up, such as after you delete something, are easier to see over a busy list, and **Undo** shows how much time is left.
- The paste popup opens faster with long lists, and the number keys always cover the first ten items.
- Ages are shorter and more exact, such as 2h 5min or 3y 2m, with the full date when you point at them.
- Filters stay when you change screens, but the search text is cleared.
- New installs start with your computer, stay in the tray when you close the window, and install updates automatically. Your current settings do not change.

### Fixed
- The item counts on the account card and the Account screen now match.
- The badge on an item that did not sync gives the real reason instead of a general message.
- Buttons and panels no longer overlap or get cut off in narrow windows.
- Pressing Escape in an item's menu closes only the menu, not the item too.
- A table exported from a note stays whole when a cell has a backslash before a vertical bar.

### Internal
- One design system: tokens.css, shared controls in src/design, docs/design.md, and design:check before every build. Tabler and Iconify are gone.
- Windows setup window drawn by the app in front of NSIS; in-app updates pass /P and never open it.
- zbus 5.19.3 clears 8 advisories; keyring 2 replaced by keyring-core with one store crate per system, same entry names.
- Group feeds keep the time of the first share per group (sync_get_share_times). No change to the wire contract or the app.db schema.
