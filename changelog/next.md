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

Spaces are now called groups, and the old groups are now labels. Labels can also have their own icon and color.

### New

- Give a label an icon and a color from the label manager, or keep a plain dot. The icon shows everywhere the label does.
- Share an item from its menu through a searchable list of your groups, each shown with its icon and members.
- Messages from the Orange Copy Paste team show in a bar at the top, and open in full when you click them.
- Click a device on the Account screen to see its details.

### Improved

- Spaces are now called groups, and what used to be called groups are now labels, so each name says what it does. Your spaces, groups and items carry over unchanged.
- Your group list shows as soon as the app opens, without waiting for sign-in to finish.
- The Groups button in the sidebar shows two people, with a dot for sync status: green when synced, blue while syncing, amber when offline.
- Create and Join on the Groups screen have clearer icons, and Create uses a deeper orange.

### Fixed

- Signing out now removes this device from your account, and the Account screen updates its device list on its own.

### Internal

- Code now says group and label too; saved data and notes from 0.7.1 are converted on first launch, tested on a copy of a real install.
- Needs server 3.0.0 (renamed routes and tables, migration 0026); apply the migration and merge backend PR #63 right after this release.
- Shared icon and color set moved to looks.ts; new label_icons roaming setting.
