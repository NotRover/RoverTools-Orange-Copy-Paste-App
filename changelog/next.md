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

This release rebuilds how the app syncs. Edits made on two computers no longer overwrite each other, changes made offline arrive as you left them, and anything that could not sync says why. Install it on every computer you use, because a coming change to sharing in spaces needs this version.

### New
- Items that did not sync are marked. A crossed-out cloud shows on the card, and opening the item shows "Not synced". Choose Upload to cloud to try again.
- The Account screen lists every item that did not sync, grouped by reason, such as "Cloud storage is full" or "Too big to sync". The list is still there after a restart, and Try again sends the items again. Before, some of these changes were lost without a message.
- When you edit the text of one note on two computers before they sync, you keep both texts. The note keeps the version that reached the cloud first. Yours is saved as a new note with "(conflicting copy)" after its title, outside every space. If the note is open at that moment, the editor moves to your copy, so you can keep typing.
- If syncing has to stop, the app tells you the reason, for example that this version is too old for the server or that the account is suspended. Your items stay on this computer.
- The Account screen shows your plan if you are on a paid one.

### Improved
- After a short network drop, the app reconnects in about a second. It used to wait at least five. If the server stays away, the app waits longer between tries, up to about a minute.
- A backlog uploads faster. Changes made offline, or a large history, now travel up to 50 at a time instead of one by one.
- An open note shows changes from your other computers as they arrive. Before, the editor kept the old text, and your next edit put it back over the new one.
- The send rules in a space are easier to predict. A rule looks at each item once, when it is created. Editing, pinning or grouping an item later never shares it, and the rules screen now says so.
- Connections to the server use a key exchange designed to withstand future quantum computers, when the server supports it.
- Your password never leaves your computer, not even for an account from an old version. If you have not signed in for a long time and your password is refused, use Forgot? and your recovery code to set a new one.
- The app now tells the server when an item from another device arrives, so we can find out why something did not sync. This records which device, when, how long it took and the reason for a failure. It never includes what you copied. The history is kept for 14 days, and the part about receiving devices for 3.

### Fixed
- Pinning an item on one computer and adding it to a group on another keeps both changes. Before, the later one won.
- A note you edited stays if another device deleted it before your edit synced.
- Pinning, grouping or sharing a note that is already synced now reaches your other devices.
- Changes made offline go out as they are when you reconnect. An item you shared and then took out again while offline is no longer published first.
- After months offline, items you deleted on another device disappear from this one too, and so do items other people removed from a space. Notes you edited here and had not synced are kept.
- An item you take out of a space stays out. Before, editing or pinning it later could share it again.
- Items you share before a space's key reaches your computer are sent once the key arrives, even if you restart the app in between.
- When someone leaves a space, everyone else can still read it after a restart, and new members can join it, even while the owner is offline. Before, they had to wait for the owner's app to open.
- When an owner takes an item out of one space, it stays in your other shared spaces. Each space also remembers who took the item out, so the line left in its place names the right person.
- A group you pick in the copy popup counts for a space's rules.

### Internal
- Signed sharing (encryption format 3) is in the app and off until the server's `v3_enabled` setting is on: signed items and member lists, security codes, and the move of existing accounts.
- Pushes carry a trace id, the version they started from, and up to `push_batch` items. Received items answer with receipts.
- Size limits and the batch size come from the server, within ranges fixed in the app. A suspended account stops syncing and keeps its session and local data.
- `tests/degraded_mode.rs` tests the database store. An ignored test runs the sync client against a local backend.
- The sync queue is now an outbox table with one row per item, and shares have a state per space. Existing installs upgrade on first start.
