# Changelog

Every shipped release of Orange Copy Paste, newest first. Generated from the
per-release files in [`changelog/`](changelog/) by
`.github/scripts/gen-changelog.sh` on each release. Do not edit by hand; edit the
source file in `changelog/` instead.

## 1.0.0 (major, stable) - 2027-01-01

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

---

## 0.8.1 (patch, stable) - 2026-12-27

The app now opens on Windows PCs that are missing the WebView2 Runtime, mostly on Windows 10, and the sidebar and Groups screen get a cleaner look.

### Improved
- Group and label icons have a rounded, filled style. The icons you picked stay the same.
- The Groups button in the sidebar shows a small pile of your first three groups in their own soft colors, and springs when you click it open. With no groups it shows a plus. The sync dot stays in its corner.
- The theme, notifications and settings buttons in the sidebar use the same rounded icons, filled while their screen is open.
- On the Groups screen, a member who cannot read the group yet shows a quiet amber "waiting for key" label instead of a warning badge. It clears on its own once the key arrives.
- In the light theme, the selected group card stays white with an orange edge, and the owner's crown is filled gold so it reads at a glance.

### Fixed
- On Windows PCs without the Microsoft Edge WebView2 Runtime, the app closed as soon as it started. It now offers to download and install the runtime from Microsoft, and setup does the same. If there is no internet connection, or you would rather do it yourself, it shows a link to Microsoft's download page.
- If the app cannot start on Windows, it now shows the error and where its log file is, instead of closing without a word.
- A message from the Orange Copy Paste team now opens with its picture already in place, instead of the picture appearing a moment later.

### Internal
- Installer: Tauri's WebView2 step is off (webviewInstallMode skip), since its NSIS download plugin cannot fetch https; a post-install hook runs the app with --ensure-webview2 instead.
- The WebView2 bootstrapper is checked with WinVerifyTrust and must be signed by Microsoft Corporation before it runs.
- A startup panic hook writes failures before setup to app.log; pre-window dialogs are task dialogs with clickable links.

---

## 0.8.0 (minor, stable) - 2026-12-24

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

---

## 0.7.1 (patch, stable) - 2026-12-23

This release fixes two sync problems from 0.7.0. Versions before 0.7.0 no longer sync, so update every computer you use.

### Fixed
- New pictures and files are no longer refused as "Cloud storage is full" after the 0.7.0 update has freed up room.
- Older synced pictures and files finish updating for 0.7.0, even when your cloud storage is nearly full.
- Items you deleted in the app's first versions no longer make the app read your whole account again after every sync.

### Internal
- The account move to signed sharing skips rows with ids from before UUIDs and asks for the free storage again as it goes (bugs #47 and #48 in docs/bugfix-history.md).

---

## 0.7.0 (minor, stable) - 2026-12-23

Update every computer you use: this release rebuilds how sync works, and older versions of the app will soon stop syncing until you update them.

### New
- When two of your computers change the text of the same note before they sync, your version is kept as a new note with "(conflicting copy)" after its title.
- Items that did not sync show a crossed-out cloud on their card, so you can spot them and choose Upload to cloud to try again.
- When syncing stops, the app says why, such as when your version is too old for the server.

### Improved
- The app reconnects about a second after a short network drop, instead of five or more.
- Changes you made offline upload faster, up to 50 at a time.
- The Account screen keeps its list of items that did not sync, with the reasons, after a restart.
- A space's send rules check each item once, when it is created, so editing, pinning or grouping it later never shares it.
- The server keeps a short history of which devices received an item, so a failed sync can be traced. It never includes what you copied.
- Your password never leaves your computer, even for an account from an old version. If yours is refused after a long time away, reset it with Forgot? and your recovery code.
- Your connection to the server is protected against future quantum computers, when the server supports it.

### Fixed
- An open note picks up changes from your other computers, so your next edit no longer puts the old text back.
- A change the server refuses is no longer lost without a message.
- Pinning an item on one computer and grouping it on another keeps both changes.
- Pinning, grouping or sharing a note that is already synced reaches your other devices.
- A note you edited stays when another device deleted it before your edit synced.
- An item you take out of a space stays out, even if you edit or pin it later.
- An item you shared and took back while offline is no longer published when you reconnect.
- When someone leaves a space, the other members can still read it and new ones can join while the owner is offline.
- Items you share before a space's key arrives are sent once it does, even if you restart the app.
- When an owner takes your item out of one space, it stays in your other spaces.
- The line left by a removed item names the right person in each space.
- A computer that was offline for months removes the items you deleted elsewhere in the meantime.
- A group you pick in the copy popup counts for a space's send rules.

### Internal
- Signed sharing (encryption format 3) is in the app and off until the server's `v3_enabled` setting is on: signed items and member lists, security codes, and the move of existing accounts.
- Pushes carry a trace id, the version they started from, and up to `push_batch` items. Received items answer with receipts.
- Size limits and the batch size come from the server, within ranges fixed in the app. A suspended account stops syncing and keeps its session and local data. The Account screen can show a paid plan; none exists yet.
- `tests/degraded_mode.rs` tests the database store. An ignored test runs the sync client against a local backend.
- The sync queue is now an outbox table with one row per item, and shares have a state per space. Existing installs upgrade on first start.

---

## 0.6.1 (patch, stable) - 2026-12-23

This release is about memory and scrolling. Browsing a long history no longer makes the app use more and more memory.

### Improved
- Scrolling through a long history keeps memory about level. The app now holds only the cards near the part you are looking at, and lets go of the rest.
- Dragging the scrollbar is smoother in a long history. The list glides along with it instead of jumping, and the scrollbar stays under the pointer. Its handle is also longer, so it is easier to grab.
- Scrollbars show a rail while you point at them or drag them, so you can see how far they go.
- The sync status label in the bottom corner is gone. The cloud icon in the sidebar shows the same status.
- Cards keep their rounded corners as they scroll up to the top bar.
- Zooming into an image follows your mouse. Click a spot to zoom in on it, then move the mouse to look around, with no scrollbars. Click again to zoom back out. The mouse wheel and a trackpad pinch also zoom, at the point you are on.
- The Spaces screen opens complete. Cards no longer jump as it loads.
- The title bar names the screen you are on.
- Preferences changed while a device was offline now sync when it reconnects, in manual mode too.
- The last sync time now counts items synced live, and no longer resets when a sync fails. The Account screen keeps showing it while you are offline.
- The account card is shorter. The last sync is an icon beside your name, and this device fits on one line with a dot for the connection. Point at any of them to read what it means. The signal stays green up to 250 ms, and every device's delay is now measured the same way, so two computers on one network read alike.
- Switching between the light and dark theme is one smooth fade. Parts of the window no longer flash or change at different speeds.
- Scrolling fast shows cards instead of an empty list, and cards on screen stay in place as others load. An image shows a blurred preview until it has loaded.
- Cards show small copies of your images instead of the full-size files. The app makes them in the background after it starts. Opening an item still shows the original.
- On Windows, the app asks for less memory while it is hidden in the tray.

### Internal
- Card lists mount only nearby cards (VirtualColumns), used by the clipboard and Spaces screens.
- Images on cards come from a `thumb://` protocol backed by `thumbs/` in app data.
- Webviews start with arguments that bound Chromium's image and graphics caches.
- Lists are pinned with SteadyScroll during scrollbar drags and very fast flicks, so the compositor does not paint ahead of React.

---

## 0.6.0 (minor, stable) - 2026-12-16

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

---

## 0.5.4 (patch, stable) - 2026-11-21

### New
- Copying something already in your history moves that entry to the top instead of adding it again, so repeat copies no longer fill the list with duplicates. The entry keeps its pin, groups and label. To keep every copy, turn off Move repeat copies to the top in Settings.

### Improved
- Right-click an entry or a note and choose Select to start selecting with that item already picked. You no longer have to turn on select mode first. Clicking anywhere outside the entries or notes ends the selection. Selected items glow orange from the left edge, the same way entries on your clipboard do. While you select, only selected items glow. Pin, Save, Copy, Delete and the other actions in the selection bar end the selection once they run, and the Groups and Share menus end it when you close them, so you can tick several first.
- Entries on your clipboard glow orange from the left edge instead of having an orange border. After you copy several entries at once, every one of them is marked In clipboard, not just the newest.
- The paste popup appears in place, at its final size, on the first frame. It used to grow, jump up near the bottom of the screen, and scale and fade in before it settled.
- On Linux the app no longer draws its own startup notice or copy and paste popups. Those windows could not be placed reliably on every desktop. A clip that is too large for history, and the short wait for sync when you quit, now show as normal desktop notifications. Update checks work as before.

### Fixed
- The light or dark theme now stays as you set it on each device. It used to follow your account, so a launch could pull the theme from another of your devices over the one you had just chosen here.
- Opening the app no longer plays a run of notification sounds. Items that could not sync, such as images refused because cloud storage is full, used to chime once each while the app caught up. They now land in the notification centre quietly for the first few seconds after launch, and a growing count on one notice sounds once instead of once per item.
- The paste popup pastes again on Windows. Since 0.5.2 the "Pasted" notice took the keyboard just before the paste, so the entry reached the clipboard but not the app you were in. The "Copied" notice no longer takes the keyboard from the app you copied in either.
- Going back from an open entry, note or space item returns you to where you were in the list instead of the top. The history also keeps loading older entries as you scroll after coming back.
- Images copied before an earlier update show again. Their cards appeared broken because the app looked for the image in its old data folder.
- Updates now install on Linux. A copy installed from the deb package used to download the update and then fail with an error. It now installs the new deb after asking for your password, then reopens.

### Internal
- Linux: dropped the XWayland default added in 0.5.3; GDK runs natively again.
- The release workflow can now finish a release whose first publish stopped at a draft.
- Linux ships as a deb only. The AppImage is no longer built; an AppImage install sees no update and has to install the deb once.
- A feed with no entry for this install is treated as no update on every platform, not as a failed check.
- Windows: the toast is shown with a non-activating SetWindowPos instead of tao's show(), which activates since tao 0.37 (bug #37 in docs/bugfix-history.md).
- The release workflow keeps the Internal section in each release's changelog file; the 14 files that lost it were restored from history.
- Removed the Dependabot config.

---

## 0.5.3 (patch, stable) - 2026-11-04

### Improved
- The search box above the history stays highlighted while a search is set, even after you click elsewhere, so a filtered list is never mistaken for the whole history.

### Fixed
- The app uses much less memory on Linux. Its windows now share one browser process instead of running one each, and after capturing an image it hands the memory back. On X11 it is also told when the clipboard changes, as on Windows, instead of reading it several times a second.
- Image cards no longer glitch when you hover over them in the grid and tiles layouts. The top of the card used to show up clipped in the next column.
- On Linux, the copy and paste notification now appears in the bottom-right corner of the screen your cursor is on, as on Windows. It used to assume a 1920x1080 screen, which put it near the middle of a larger display and ignored a second monitor.
- On a Wayland desktop the startup splash and the notifications now show up. The app runs through XWayland there, because native Wayland lets no app place a window or keep it on top, which left both in the middle of the screen behind the main window. Set GDK_BACKEND=wayland before launching to go back to native Wayland.

---

## 0.5.2 (patch, stable) - 2026-11-04

The app comes to the Mac, Settings is one page with a contents list, devices carry their computer's name, you can point the app at your own server, and the copy popup is instant again.

### New
- The app now runs on a Mac, on Apple silicon and Intel. Each release has a `.dmg` for each chip, and updates install from inside the app as on Windows. The hotkeys are Cmd+Shift+V and Cmd+Shift+C, and the Shortcuts screen shows the Mac keys.
- On Linux and macOS, copied files and rich text are now captured into history and copy back out, as they already did on Windows, and image entries are labelled with the date and time.
- Developer options, at the end of Settings. Turn them on, after a confirmation, to point the app at your own server, inspect the sync connection, and read updates from your own feed. They are off by default and the default server does not change unless you tell it to.
- Point the app at a self-hosted server with one URL. Enter the server, press Discover and it fetches the rest from the server, then Test connection checks it before you save. A self-signed certificate can be pinned by its fingerprint, and plain http is allowed on a private network when you turn that on.
- The Connection panel under Developer options shows what the sync engine sees: whether the server answers and how fast, whether its database and Redis are up, the WebSocket state, the sync cursor, the pending queue and your storage use. The small button next to Reachable sends 5 requests in a row and shows their average.
- Reset to default, above Update feed under Developer options, puts the app back on the server the app shipped with after a confirmation. It stays greyed out while you are signed in.
- Search settings from the box above the list. It shows only the settings whose name or description contains what you typed.

### Improved
- Devices on the Account screen are listed under the computer's own name, such as the one Windows or macOS shows in its settings, instead of a generic "Orange CP" label, with a Windows, Apple, Android or Linux logo beside it. A device already registered picks up its name the next time it starts.
- Settings is one scrolling page again, with a contents list beside it. Pick a group in the list to jump to it, and the group you are looking at is lit as you scroll. The page is centered like the Account screen.
- A yellow asterisk marks any setting you have changed from its default, on the setting and on its group in the list, so you can see at a glance what is not stock.
- The Developer group and the Cloud sync card on the Account screen are each one card with divided rows instead of several stacked cards, and the Cloud sync rows say what they do in one line beside their control.
- The Passive sync mode is gone. Realtime already pulls in the background every 5 minutes, so Passive only delayed what you saw. A device that was on Passive is now on Realtime.

### Fixed
- The copy popup and the desktop notification show the moment you copy, instead of after the entry is written to disk.
- In-app toasts close when their progress bar ends. They used to stay up for as long as the app was busy after the bar had run out.

### Internal
- Release workflow builds and signs macOS bundles for both chips; Apple signing and notarization secrets are optional and documented in docs/releasing.md.
- tauri-plugin-deep-link 2.6.2 -> 2.6.3, which fixes the Linux build against rust-ini 0.21.3 (the failed v0.5.1 run).

---

## 0.5.0 (minor, stable) - 2026-10-29

Your history and notes now live in one local database, you can encrypt it, and the app has a new icon set.

### New
- Encrypt your history and notes on this PC from Settings > Data. It encrypts the text of every entry and note with a key kept in your computer's credential store, so a copied database cannot be read. It is off by default, and turning it on or off rewrites everything in a few seconds.
- Encrypted entries show a shield next to the cloud icon on their card, so you can see which entries are protected on this PC.
- Open the app log from Settings > Data. The app keeps a log file on disk, with no clipboard contents in it, that you can attach to a bug report.

### Improved
- Every copy is saved the moment it happens, so a crash or a forced shutdown no longer loses recent entries, and the app no longer repairs its files at startup.
- The first start after updating moves your history, notes and sync records into the new database, and the start after that removes the old files. The data folder then holds only the database, your images and files, settings and the log.
- A new icon set across every screen and popup. The icons in the card footer are smaller and bolder so they read at a glance, the notification bell has its own rounded shape, and the copy popup has its own icon on the Shortcuts screen.

### Fixed
- The startup splash now shows the download progress of an update instead of a spinner that never moved.

### Internal
- `app.db` (SQLite, WAL, write-through per mutation) replaces the MessagePack files and the JSON sync records; `storage/import.rs` migrates them once. The flush loop, dirty flags, seal and quarantine machinery are gone.
- `logging.rs` writes every `log` record to `logs/app.log` with size rotation; `crash.log` is folded into it.
- Encryption at rest is AES-256-GCM on the text columns with a per-install keychain key and a per-row flag (schema v2), not a page cipher.
- `@tabler/icons-react` replaces `@phosphor-icons/react`; the splash window joins the default Tauri capability; Claude Code settings tweaks.

---

## 0.4.3 (patch, stable) - 2026-09-29

This release keeps your clipboard history through restarts, reboots and new PCs. Anything your account holds that is missing on a PC now comes back on its own, and you can also ask for it from the Account screen.

### New
- The Cloud sync section of the Account screen has a new "Restore from cloud" card with a "Restore" button. It downloads anything your account holds that is missing on this PC, then shows what it did, such as "Restored 1,445 items." or "Nothing to restore." Items you deleted stay deleted.
- Missing items now come back without you asking: after every sign-in, at startup, when you first get access to a space on this PC, and when your account holds more of your items than this PC does. In "Manual" sync mode this waits until you press "Refresh" or "Restore".

### Improved
- Clipboard history no longer stops at 100 entries. Older entries stay until you delete them or clear your history. The size limit for a single entry is unchanged.
- Entries are no longer cleared when your PC restarts. Before, unsaved entries were removed after every reboot even with "Keep history across restarts" on.
- The first start after updating can bring back older synced entries that the old 100-entry limit, a restart with "Keep history across restarts" off, or the reboot clear had removed, along with items you deleted whose removal never reached the cloud. For long-time users this can be thousands of entries. Delete the ones you do not want and they stay deleted.
- "Keep history across restarts" is now on by default, including on existing installs where you never changed it. With it off, only pinned and Saved entries and anything in the cloud or a space stay after a restart. If you want it off, turn it off in Settings on each PC.
- "Auto-save copied entries" is now on by default, including on existing installs where you never changed it. Every new entry goes to the Saved group, so "Clear history" keeps it and only removes entries copied while Auto-save was off. To have "Clear history" remove new entries, turn off "Auto-save copied entries" in Settings on that PC.
- "Keep history across restarts" and "Auto-save copied entries" now apply to each PC separately and no longer follow your account. Changing one on this PC leaves your other PCs as they are. Your theme, layout, sort order, groups and your other synced settings still follow your account, as before.
- Quitting, restarting or installing an update now waits up to 10 seconds for uploads and downloads that are already running. The window goes away at once and a notice says "Finishing sync". Anything still running after that finishes the next time you start the app. Opening the app during the wait cancels the quit.
- The recovery code now has its own line on the Account screen, with a "Replace" button once you have saved one, or "New code" if you have not.
- "Remove from cloud" on the Account screen now asks first in the same dialog as deleting an item. Before, a second click within 3 seconds removed everything. Tick "Don't ask again" to skip it, and turn it back on in Settings under Confirmations.

### Fixed
- A PC signed in to sync could show an empty clipboard history, with nothing in your spaces, after a restart, while your other PCs still had everything. If this happened to you, update the app: the missing items come back at the next start, or press "Restore" on the Account screen.
- Signing out and back in with the same account no longer leaves a PC with an empty history. Before, items this PC had downloaded once were never downloaded again.
- Signing in on a new PC no longer replaces your account's settings with that PC's defaults. The PC now takes your account's settings first and applies them, and after that sends only the settings you change on it.
- The layout control could show one layout while the history showed another, such as tiles selected with the history in two columns. Empty or unknown layout and sort values from your account are now ignored.
- A PC with no groups of its own no longer clears the groups on your other PCs. As a result, deleting your last group on one PC leaves the groups on your other PCs in place.
- Pinning or unpinning an entry is now saved with "Keep history across restarts" off. Before, the change could be lost when the app closed.
- Turning on "Keep history across restarts" no longer replaces your saved history with only the entries the app held at that moment.
- Saving history no longer deletes the images and received files of entries that were missing from the app at that moment, so those entries keep their pictures and files when they come back.
- With "Keep history across restarts" off, quitting the app now also deletes the images and received files of the entries it clears.
- Installing an update no longer closes the app before it has saved your newest entries.
- Items you delete stay deleted. The removal is recorded before it is sent, so a restore or a sync that runs at the same moment cannot bring the item back. An item you delete while signed out or with sync off stays deleted on this PC, but it stays in the cloud and on your other devices.
- If the app cannot load your clipboard history when it starts, it now tries again instead of showing an empty history that looks like your entries are gone. If it still cannot, it says "Could not load your clipboard history. Nothing was deleted. Restart the app to try again." Your history shows as soon as a later load works, such as when you come back to the window.
- Filters from the "Cloud" section, such as "In cloud" or a space, and the "Mine" and "From others" filters no longer apply while you are signed out or the app is still signing you back in. Before, your clipboard history or notes could look partly or completely empty with no filter showing. Your choices are kept and apply again when you sign in.
- Changing your theme, layout, sort order, "Number-key paste slots", or your groups and their colors now reaches your other running PCs within a few seconds. Before, the change went out only when the app restarted or another synced setting changed. A new layout or sort order shows on the other PC the next time you open its clipboard history.
- A settings sync that could not finish, such as on a PC that went offline, no longer undoes a change you make on another PC afterwards. Before, the next sync could send a setting that PC had just received, such as your theme, back over the newer one.
- On Windows, updating from version 0.3.7 or older no longer resets your theme, layouts, sort orders, filters, groups and group colors. If you already updated to 0.3.8 or later, this cannot bring back what is kept on each PC, such as the notes layout and sort order and your filters, so set those again. If you are signed in, this version brings your synced settings back from your account, unless that PC already sent its reset values there. That happened if you changed an option such as "Close to system tray" on that PC after the reset. In that case, set your synced settings again.
- With "Keep history across restarts" off, an item copied just before you quit, restart or update, or one still arriving from another PC or a space, is no longer lost. It stays until its upload or download has finished, even if the app closes or crashes first.
- If the app cannot read one of the files it uses to track synced items when it starts, it now keeps every entry for that session instead of clearing your cloud and space entries, and leaves that file as it is.
- With "Keep history across restarts" off, quitting no longer removes a received file you still have copied, or its entry, so pasting it after the app has closed still works.
- A received file that is downloaded again no longer leaves a half-written folder when the download or the app stops part way. A file you already have is not downloaded again when only its pin or groups change.
- Two settings syncs in a row, or a settings file the app could not save, could undo a settings change. Both now keep your newest values.
- Missing items now come back after a start where the first sync failed, such as starting offline, as soon as a later sync works. Before, they waited for the next sign-in.

### Internal
- Sync engine: an additive restore sweep downloads account rows this install lacks. It runs after each sign-in, at launch and on Refresh when `id_map` lists missing rows or the own-item count from `/sync/breakdown` is ahead, and on a space's first key arrival (a durable once-per-space gate). Manual mode defers it; the sweep replaces `backfill_pull`.
- Deletes are write-ahead: every Delete is persisted to `sync_pending.json` before it is sent, and a delete with no client writes a permanent `local_only` marker in `id_map.json` instead of queuing a tombstone.
- Settings sync: three-way merge of server, local and last-synced base, pulled before the first push and applied to the running app. `keep_history` and `autosave` no longer roam, and empty or unknown values are refused.
- Settings sync: the PUT sends `base_updated_at`, the stamp of the blob the round pulled, so the server stores it only over that blob; a refused round keeps what it applied in its base and merges again against the newer blob. Needs the backend's conditional PUT deployed; an older server ignores the field and stays last-write-wins.
- Persistence: `MAX_HISTORY` and the reboot clear removed; the full save no longer sweeps `images/` and `received-files/`; a far smaller file moves the old `.bak` to `.bak.prev`; history is flushed before the cursor moves, at quit and before the updater exits; pins flush with Keep history off.
- Fixed in passing: the sealed-leftover lock deadlock, a queued Delete dropped when its tombstone could not be built, `backfill_pull` swallowing page errors, a personal-delete race with Pull and Live downloads, and duplicate tombstones from a flush during a delete fan-out.
- Rust tests cover the uncapped history store and its upgrade, the restore sweep and its delete guards, write-ahead and offline deletes, the settings merge and the `.bak.prev` rotation; the degraded-mode suite is updated.
- Safe quit: `sync_pending_work.json` is a write-ahead record of uploads and blob downloads, part of the Keep history off keep set and re-driven at launch. `ExitRequested` and `flush_for_restart` stop new sync work and wait up to 10 s, rotation drain included; a relaunch during a quit's wait cancels it; both restart commands are now async; a failed install keeps the downloaded update. The keep set also covers drained queue ops, pending shares and received items, and is read under the history lock; merges write the id_map row before the upsert.
- Unreadable `id_map.json`, `sync_pending.json` or `sync_pending_work.json` keep everything for the session and are never written that session. File re-extracts are staged and renamed into place. `sync:collect-settings` carries a round number that `sync_settings` checks; the restore gap counts own running downloads, and a sweep rebuilds lost id_map rows for own rows it finds here.

---

## 0.4.2 (patch, stable) - 2026-09-27

This release makes the app's errors and labels say plainly what happened and what to do.

### Improved
- Errors now say what went wrong in plain words, such as "Sign in on the Account screen first." or "Confirm your email address first.", instead of raw server codes.
- A failed image or file upload now tells you to try again later instead of showing a technical error.
- Removing items you did not share yourself now explains that other members shared them, instead of saying there is nothing to remove.
- Sign-in and recovery buttons now say what they do: "Continue" and "Use the recovery code" replace the old "Unlock" buttons.
- Settings descriptions no longer mention Windows on Linux, and the copy and paste notification options describe the action rather than a key combination.

### Internal
- Docs across the app, backend and website rewritten to the writing guide; command-error handling documented; submodule bumps.

---

## 0.4.1 (patch, stable) - 2026-09-26

This release updates the libraries the app is built on to fix known security issues.

### Fixed
- The app framework and two of its networking and data libraries are updated to versions that fix published security advisories.

### Internal
- Bumped tauri to 2.11.1, quinn-proto to 0.11.18, serde_with to 3.23.0 and @tauri-apps/api to 2.11.1.
- Release workflow: only the owner can start a release; signing secrets live in a main-only release environment. Dependabot config added.
- Submodule pointer bumps and CLAUDE.md updates.

---

## 0.4.0 (minor, stable) - 2026-09-26

### New
- Passwords must be at least 8 characters. This applies when you sign up, change your password, or set one after signing in with Google.

### Improved
- Changing your password now asks for your current one first, and creating a recovery code asks for your password. Both actions can open your account from another machine, so only someone who knows the password can do them.
- A device you revoke from the account screen is signed out within seconds, even while it is running, instead of keeping access until its session expires.
- Links inside copied web content open in your browser only when you click them in the viewer. Previews no longer follow links on their own.
- Joining a space from a link now shows the join form with the code filled in, so you confirm before joining.

### Fixed
- Copied web content is cleaned before it is shown, so a page cannot run scripts or load remote images inside the app.
- Your account password now stays on your device. Signing in sends a separate login key derived from it, so the service that checks your sign-in never holds the password that unlocks your data. Existing accounts switch over the next time you sign in, with nothing to do and nothing re-encrypted.

### Internal
- Client: `derive_master` (Argon2id, email-salted) split with HKDF-SHA256 into `derive_auth_key` (the Supabase credential) and `derive_kek` (wraps the UMK, AAD `umk-envelope-v2`). Legacy `umk-envelope-v1` envelopes are opened read-only and re-wrapped on sign-in, then the Supabase credential is replaced.
- Backend `docs/architecture.md` section 7.1 documents the split and the migration; no backend code change.

---

## 0.3.8 (patch, beta) - 2026-09-21

This release points the in-app updater at the current release location.

### Fixed
- The updater now checks for new versions in the right place, so update checks and downloads work correctly.

### Internal
- Publish releases from the app repo instead of a separate releases repo; the stable and beta update feeds and the download links now target the app repo.
- Convert the ASCII architecture diagrams in the READMEs and docs to themed Mermaid.
- Add a generated CHANGELOG.md index and keep every release instead of pruning old ones.

---

## 0.3.7 (patch, beta) - 2026-09-16

### Improved
- Account sync now runs on its own dedicated address. Existing sign-ins keep working; just update the app.

### Internal
- Move the sync API to `api.orangecp.rovertools.ctx.cl` (app-scoped) in the client and backend, with the status dashboard on `status.rovertools.ctx.cl`. The site and password-reset page stay on the current pages.dev host; `rovertools.ctx.cl` is held for a future site. Clean cutover, no alias.

---

## 0.3.6 (patch, beta) - 2026-09-15

### Fixed
- Copying several history entries at once now confirms it worked with a short message, and tells you when a selection could not be copied instead of looking like nothing happened.

---

## 0.3.5 (patch, beta) - 2026-09-14

This release adds bulk copy from selection mode and rounds out the paste popup with a keep-open option, an in-app guide, and clearer previews.

### New
- Copy several clips at once. In selection mode a new Copy action puts every selected entry on the clipboard together: text entries join into one block, and files or images copy as a group. If you mix text with files or images, Copy turns off and tells you which kinds clash.
- Choose whether the paste popup stays open after you copy. A new setting, "Keep paste popup open after copying," leaves the popup up so you can grab another clip; pasting still closes it. It is on by default.
- A quick guide in the paste popup. A "?" in the header lists how to paste, use the number keys, and reach the per-row pin, copy, and delete actions.

### Improved
- The paste popup preview now shows the full file or image name instead of cutting it off.
- The paste popup fits all ten number-keyed rows without scrolling, and the preview panel slides in when you open it.

### Fixed
- The close button in the paste popup is no longer clipped at the window edge.

### Internal
- Documented the relaunch-focus root cause in the bugfix history.

---

## 0.3.4 (patch, beta) - 2026-09-07

Launching the app while it is already running now reliably brings the window you already have to the front.

### Fixed
Starting the app while it was already running in the background could open a fresh copy behind the startup toast instead of showing the window you already had. It now brings the running app to the front, the same as clicking the tray icon or the taskbar.

---

## 0.3.3 (patch, beta) - 2026-09-07

Starting the app while it is already running now brings it back into focus.

### Fixed
Launching the app while it is already running in the background now brings its window to the front, the same way clicking the tray icon or taskbar entry does. Before, a second launch just flashed the startup toast and left the app in the background.

---

## 0.3.2 (patch, beta) - 2026-09-06

A refreshed startup experience and a hands-off way to stay current. The splash now lives quietly in the corner, tells you when an update is waiting, and can install it for you.

### New
- The startup splash is now a small card in the bottom-right corner instead of a box in the middle of the screen. It slides in by the tray, shows a quick tip for using the app, and slides away on its own.
- The splash checks for a newer version as the app starts and tells you when one is available, so you find out at launch rather than the next time you open Settings.
- You can now have updates install themselves. Turn on "Install updates automatically" in Settings under Updates, and when a new version is found at startup the app downloads and installs it before it opens. Nothing installs while you are working, only at launch, and it is off until you turn it on.
- The copy and paste popups can be moved. Drag either one by its header to shift it out of the way for that appearance.

### Fixed
- The copy popup no longer pops up again when you use the copy shortcut on something that is already at the top of your history. It appears only when something new is actually captured.

---

## 0.3.1 (patch, beta) - 2026-09-03

A round of clipboard, sharing, and image-viewer refinements, with fixes for notifications and synced items.

### New
Copied bundles of files now show as a preview grid or list with a chip marking the bundle, so you can see what is inside at a glance.

The image viewer has an Original size option next to Fit, and the magnifier zooms in and out on its own from wherever you are.

Clicking a space notification for a comment, invite, or join request now opens that space. Space activity also shows a desktop notification while the app is open, unless you are already looking at that space.

Spaces have a delete-for-me option, and removing a shared item from a space now asks you to confirm and explains what the removal does.

### Improved
Your cloud storage breakdown loads much faster, without the long counting wait.

Cloud storage stats now count only the items you uploaded, and the app remembers whether you last viewed This device or Cloud.

### Fixed
A join request notification can be acted on directly and clears itself once you have answered it.

A space you just created no longer shows up twice in the list.

An item someone shared with you no longer comes back as your own after you delete it.

---

## 0.3.0 (minor, beta) - 2026-09-02

Files and folders now sync across your devices, and deleting synced or shared items is clearer and safer to do.

### New
Files and folders now sync across your devices, sent as a single zipped copy that unpacks on the other side.

Deleting a synced item now asks you to confirm first, and the prompt spells out what the delete does. A "Don't ask again" option turns it off.

Deleting an item someone shared with you now removes it from all your devices at once, while it stays in the space for everyone else.

### Improved
The copy and paste quick popups have a cleaner, redesigned look.

The quick-copy popup opens faster.

Removing an item from the cloud now says it stays on this device and leaves your other devices.

### Fixed
Images copied while offline now retry on their own and catch up once you are back online.

Opening the delete confirmation from a quick popup no longer floods the app and can hang it.

---

## 0.2.3 (patch, beta) - 2026-08-29

A fix for password reset, which stopped working after the sync service changed
addresses.

### Fixed
- The link in your password reset email opens the app again. Requesting a new
  password from the sign-in screen now works from start to finish.

### Internal
- Reset landing page moved to the public site, with the API host forwarding to it.
  Client, backend and website docs updated to match.

---

## 0.2.2 (patch, beta) - 2026-08-28

Times were wrong whenever two of your devices disagreed about the clock, so an item
that had just arrived could claim to be minutes old. This release measures every
timestamp against the same clock, and adds a way to filter a list by who added what.

### New
Filter by who added an item. The clipboard, notes and Spaces filters each have a Mine
switch and a From others switch, so you can narrow a list down to your own items or to
what other people sent. Picking one clears the other, and each shows how many items it
would leave.

### Fixed
Something copied on another device no longer shows the wrong age. Every timestamp is
now measured against one shared clock instead of whichever machine happened to write
it, so an item that just arrived reads as new. It also lands in the right place when
you sort by time.

The cloud and sharing filters no longer run their labels together. Each option is now
given room in proportion to how long its label is, rather than an equal share, so the
counts stay readable at every window size.

The Clear button on the active filter bar no longer looks cut off. It now fills the end
of the bar and follows its rounded corner.

---

## 0.2.1 (patch, beta) - 2026-08-28

Two fixes for the Spaces feed. Placeholders for items taken out of a space now sit where
the item was, and they say who took it out.

### Fixed
- A placeholder for an item removed from a space now sits where the item sat, among the
  things it was shared alongside. It used to land under the day it was taken down, in a
  date group of its own with nothing around it to say what it referred to.
- The placeholder now names who removed it. Taking your own item out of a space read as
  "A space owner took this item out of the space", describing you in the third person as
  somebody who had moderated you. It now says "You", and when it was someone else it uses
  their name.
- The picture on a "Shared by" chip no longer shows a broken-image icon. A profile
  picture that cannot be loaded falls back to initials, the way every other picture in
  the app already did.

### Internal
- Backend: creating a space now announces it to the creator, so their connection picks up
  the new space. The owner could not see anything a new member shared until they
  restarted the app.
- Backend: the realtime hub re-resolves a user's channels itself when their membership
  changes, rather than depending on the client to ask.
- Backend: a removal record names the remover's own row as the author when there is one,
  instead of whichever row the database returned first.

---

## 0.2.0 (minor, beta) - 2026-08-24

Anything you open now gets the whole window. A clipboard entry, a note, or an item someone
shared with you opens into a full view instead of a cramped panel, and the note editor
gains zoom.

### New
- Open a clipboard entry to fill the window, with text, images, HTML, and file lists shown
  at a readable size and zoom for the ones that need it.
- Set what a single click on an entry does, copy it or open it. Whichever you pick, the
  other happens on a double click.
- Items shared into a space open the same way, with the same view controls and zoom a
  clipboard entry gets.
- A note shared into a space opens in the note editor, so it reads the way your own notes
  do.
- Zoom the note editor with the buttons or with Ctrl and plus, minus, or nought. The size
  carries over to the next note you open.
- Expand the note editor to fill the window and hide the note list.

### Improved
- Opened items look the same on the clipboard, notes, and Spaces screens, with the same
  controls in the same place.
- The search bar gets out of the way while something is open, so the item has the screen
  to itself.
- The note editor matches the rest of the app, with pin, groups, and delete gathered into
  one menu.
- Cloud sync moved to a new server. Older versions cannot reach it, so update to keep
  syncing.
- Scrollbars look and behave the same everywhere, and none of them sit against the window
  edge any more.
- Searching your history stays fast when it holds a very large entry.

### Fixed
- Copying something enormous no longer stalls the app. Anything over 4 MB is refused as
  you copy it, and the app tells you why.
- Your settings reach the cloud again. They were collected and then never sent, so your
  other devices kept the old ones.
- Deleting a group now removes it from your notes, instead of leaving it there with no way
  to get rid of it.
- An item withdrawn from a space now disappears even from a device that was closed when it
  happened.
- Right-clicking no longer opens the browser's own menu, and Refresh no longer throws away
  what the window was holding. Cut, copy, and paste still work wherever you can type.
- The list of spaces lines up with the buttons underneath it.

### Internal
- Backend moved to a self-hosted VPS behind Docker and Caddy, with the deploy runbook,
  hardening notes, and design memo in the backend docs.
- Dropped 29 unused icons, an orphaned component, 46 dead CSS rules, a Tiptap dependency,
  5 dead Tauri commands, and 5 dead Rust helpers; the bridge reconciles at 129 to 129.
- Removed the unread settings_updated_at field, with tests pinning that an older
  sync_state.json still parses.
- Space removals now travel on pull as well as the socket, behind serde(default) so a
  client ahead of the backend still parses.
- MAX_INLINE_SYNC_BYTES derives from the server row limit so the two cannot drift; history
  files written before the cap are pruned and the amount reported.
- Extracted the HTML sanitiser into a shared module so the card and the viewer cannot
  disagree.
- Docs: migration-safety guidance for the VPS deploy, the DEPLOY.md home row, bugfix
  history for the empty-spaces-list regressions, and several backend submodule bumps.

---

## 0.1.16 (patch, beta) - 2026-08-21

This release is about staying signed in. The app no longer shows the sign-in screen while
it is still reconnecting your account, and closing or relaunching it while it renews your
session no longer throws that session away.

### Fixed
- The app no longer shows the sign-in screen while it is still reconnecting. You see a
  reconnecting message instead, so you do not sign in again over a session that was
  coming back on its own.
- Quitting from the tray, closing the window, or launching the app again while the first
  copy is still running no longer signs you out. Each of those waits a moment for a
  session renewal in progress to finish.
- Installing an update no longer loses the last few seconds of what you copied.
- Passive sync mode works from the moment the app starts. Items arrive on their own
  schedule, and reminders about a Manual queue waiting to upload or storage running low
  appear again, without you needing to open the Account screen first.
- An item you delete while offline stays deleted. The pending deletion could be dropped
  if the app closed part way through a sync, which brought the item back.
- Release notes in the Settings update card show their headings and lists instead of raw
  markdown.

### Internal
- Client: one construction site for the sync client, so startup begins the same
  background loops the commands do. Flush and pull is serialised on its own lock, and the
  pending queue keeps a write-ahead copy across a flush so an interrupted one replays.
- Client: a rotation guard marks the window where a refresh token has been spent but its
  replacement is not yet stored. Every exit path drains it, and a relaunch waits on a
  marker file before force-killing the instance it replaces.
- Backend: the Redis pool health-checks and retries, since building it from a URL
  inherited zero retries and no health check. Presence lookups degrade to offline instead
  of failing a request and are batched into two round trips per space, publishes are
  best-effort with a dropped-event gauge, and the pub/sub listener reconnects instead of
  stopping silently.
- Backend: an unreachable JWKS endpoint answers 503 with a retry hint rather than 401,
  and token decoding allows 30 seconds of clock skew.
- Docs: bugfix history entries 18 and 19, a shutdown and rotation window section in the
  client architecture doc, the presence hint contract in the backend architecture doc,
  and a correction to the migration claim in CLAUDE.md.
- Website submodule updated with the landing page bento and hero mockup work.

---

## 0.1.15 (patch, beta) - 2026-08-20

The app can now tell you things without you looking at it: a short sound when something
happens, and a Windows notification when you are working in another window. It also fixes
a password reset that could leave you locked out of your account.

### New
- The app plays a short sound when a shared item arrives, someone asks to join your
  space, a space opens up for you, or an action is refused.
- Windows notifications appear for those same events, but only when the app is not the
  window you are working in, so a toast never lands on top of what you are already
  looking at.
- Settings has new Notifications and Sounds sections, with a button to play each sound
  before you decide to keep it on.
- Sounds for copying and pasting are available but off by default, since they fire far
  more often than the rest.

### Improved
- Scroll bars on Settings, Account, and the note editor are now inset to match the rest
  of the app instead of sitting flush against the window edge.
- Rows on Settings and Account have a bit more space between the label and its divider,
  so long option lists read less crammed.

### Fixed
- Password reset works again after failing on the step right after you opened the reset
  link. It also tells you plainly when a link was already used or came from a different
  install.
- Sign-in errors now say what went wrong in plain language (wrong password, unconfirmed
  address, expired session, email already in use) instead of a raw server error with a
  status code.
- Opening the app no longer announces every space you already belong to as newly
  available; you are told once, when access actually arrives.

### Internal
- Release pipeline now mirrors the changelog into the releases repo, and every past
  release has been backfilled into the changelog directory.

---

## 0.1.14 (patch, beta) - 2026-08-20

Joining a shared space is quicker: ask for access with a code or link, and you are in and working the moment a member approves you.

### New
- You can now request access to a space instead of needing a direct invite. Share or open a space code or link, and once any member approves the request you join, with the space key handed to your device automatically.

### Improved
- Joining a space no longer makes you wait. You enter and can read the space right away, and only writing to it pauses until the space key arrives, rather than the whole space being blocked until then.
- The download progress bar in the update notification moved under the Download button, so the notification has room to show readable release notes while an update downloads.

### Fixed
- You no longer get signed out unexpectedly. As long as your device is still registered, the app keeps your session instead of dropping it when a server check comes back ambiguous.

### Internal
- Documentation consolidation, the new changelog directory flow, and backend submodule updates.

---

## 0.1.13 (patch, beta) - 2026-08-19

A round of interface fixes, with clearer feedback when a space invite is turned down.

### Improved
- When a space invite is refused, the app now tells you why and shows it as a toast, instead of failing quietly.

### Fixed
- The paste slots menu and the account card work again after a display issue had broken them.
- A space error no longer shows up in two panels at the same time; you see it once, where it belongs.

### Internal
- Render server configuration in the MCP settings, plus backend submodule updates.

---

## 0.1.12 (patch, beta) - 2026-08-19

Recovery codes make a forgotten password survivable, and a new cloud view shows exactly what you have stored so you can manage it.

### New
- You can set a recovery code when sync is on. Your synced data is encrypted with a key only your password unlocks, so a forgotten password used to mean losing access to everything synced; the recovery code is a second way back in.
- A new cloud view in your account shows what you have stored, grouped by type, and lets you open any item directly instead of guessing what is taking up space.
- Space invites are now managed from a single popover, so creating, sharing, and revoking them all happen in one place.

### Improved
- A space invite can be shared as a web link instead of only a deep link, so it opens for people who do not have the app installed yet.
- When an item cannot be uploaded, the app now tells you the reason instead of just failing.

### Fixed
- Password reset links work again, and resetting your password keeps your synced items instead of stranding them.
- After signing in with Google, you can retry your password without starting the whole login over.
- A refused image upload no longer leaves orphaned storage behind in the cloud.
- Removing items from the cloud no longer deletes the copies on your own device.
- Screens now stay current on their own, without switching away and back to force a refresh.
- Clearing a notification now sticks, instead of the notification reappearing.
- A note title can be changed and cleared again.
- Manual sync mode no longer holds your uploads back until you switch modes.
- A saved file is never replaced with a version holding less than it already had.

### Internal
- Supabase MCP configuration, permissions and section-sign documentation, and backend submodule updates.

---

## 0.1.11 (patch, beta) - 2026-08-18

You can now comment on anything shared into a space, and every destructive action gives you a chance to undo it.

### New
- Comment on any item shared into a space, so a shared clip or note can carry a conversation instead of standing on its own.
- Open a comment thread in a popover straight from the comment chip on an item, without leaving the feed.
- Select several items in a space at once and remove them together, instead of one at a time.
- Every destructive action now has an undo window, so a mistaken delete or removal can be taken back before it sticks.

### Fixed
- Tagging someone in a comment no longer leaves the raw markup showing in the box.

### Internal
- Backend submodule updates.

---

## 0.1.10 (patch, beta) - 2026-08-18

Invites and alerts now live in one place, and a new manual sync mode lets you decide exactly when your data goes up.

### New
- A single notifications area gathers space invites, space changes, sync problems, and messages from the team, so alerts are no longer scattered across the app.
- Manual sync mode syncs only when you ask it to, for when you want to control exactly when uploads happen rather than have them run on their own.

### Fixed
- A shared entry now shows who actually wrote it, rather than crediting the wrong person.
- A shared image is no longer treated as your own while it is still downloading.
- Stale sync bookkeeping left behind on this device is now cleaned up, so old state does not linger and cause confusion.
- Removal wording, resharing, and presence in spaces were corrected.

### Internal
- Backend submodule updates.

---

## 0.1.9 (patch, beta) - 2026-08-18

Sharing now respects who owns what: only the person who created an entry can change it.

### Fixed
- Only the author of a shared entry can change it now, so someone else in the space cannot alter what you shared.
- Cloud actions are no longer offered on entries you did not write, matching what you are actually allowed to do.
- Card chips appear in the same order on every screen, so items look consistent as you move around the app.

### Internal
- Backend submodule updates.

---

## 0.1.8 (patch, beta) - 2026-08-18

A batch of reliability fixes for signing in, staying signed in, and joining spaces.

### Fixed
- Google sign-in no longer hangs partway through.
- You are no longer signed out after installing an update; your session carries across the upgrade.
- A busy settings file no longer resets your preferences back to defaults.
- Shared entries now show who shared them.
- New members of a space no longer sit waiting on the space key before they can take part.
- Joining a space no longer fills the feed with items that had already been removed.

### Internal
- Backend submodule updates.

---

## 0.1.7 (patch, beta) - 2026-08-17

A small fix that makes removals in a space accountable.

### Fixed
- When an item is removed from a space, the app now shows who took it out and when, instead of leaving the removal unexplained.

---

## 0.1.6 (patch, beta) - 2026-08-17

Cloud actions now live on every item, and a run of fixes makes sync and spaces clearer about what is happening.

### New
- Upload, remove, or filter by cloud state directly from any clipboard entry or note, instead of only from a separate screen.
- A space now shows who shared each item, and what happened when one is removed.

### Improved
- The update notification is clearer and shows release notes you can actually read.
- Filters now show how many items each option would leave you before you apply it, so you can see the effect of a filter in advance.
- Cloud icons now mean one thing each, and card badges are readable at a glance rather than crowded.
- The app tells you what happened when you upload or share an item, instead of leaving you to guess whether it worked.

### Fixed
- Uploading an older note to the cloud works again.
- Space invite links open the app, and invite codes copy with their dash intact so they paste and validate correctly.
- Removing an item from the cloud now also clears the copies other devices had uploaded, instead of leaving them behind.
- The three leftover test notes no longer appear on the notes screen.

### Internal
- Backend submodule updates, including the space entry-removed event.

---

## 0.1.5 (patch, beta) - 2026-08-16

The Spaces screen is reworked around one shared space, and uploads are sturdier and clearer about what they are doing.

### New
- A shared space lets you sync clips and notes with other people, with cloud sync you can slow down when you do not want it running at full speed.
- See which items came into a space and which went out, so the flow of shared content is visible at a glance.
- The app checks that an upload fits before sending it, so you find out up front instead of after a failed transfer.
- You can turn off the cloud badge on cards from settings, if you would rather not see it on every item.

### Improved
- The Spaces screen now puts your spaces on the left and what each space does on the right, with resizable side panels that reopen where you left them.
- The space list groups by who is around, and the rules column stays in view with quieter chips, so the panel is easier to read.
- Destructive buttons now look different from ordinary ones, so a delete is harder to hit by accident.

### Fixed
- Images upload again, and older items can be synced by hand.
- Uploads no longer flood the server or report failures that did not actually happen, and bulk uploads no longer fail outright.
- The connection state shown right after startup now reflects reality instead of a stale value.

### Internal
- Backend submodule updates, including the blob storage work.

---

## 0.1.4 (patch, beta) - 2026-08-15

Sync holds its connection and is clearer about what it is doing.

### Fixed
- Sync now stays connected instead of dropping out, and shows what it is currently doing, so you are not left wondering whether your data is actually going up.

### Internal
- Backend submodule updates.

---

## 0.1.3 (patch, beta) - 2026-08-15

You stay signed in across restarts, updates, and reinstalls, and the window remembers being maximized.

### Fixed
- Your sync session now survives restarts, updates, and reinstalls, so you are not asked to sign in again every time you reopen the app.
- The app no longer forgets that its window was maximized when you restart it.

### Internal
- Release pipeline documentation and a fix to the release-notes preview in the release skill.

---

## 0.1.2 (patch, beta) - 2026-08-15

The updater keeps looking for new versions the whole time the app is open, and the installed app now identifies itself properly on your system.

### Improved
- The app checks for updates continuously while it is running, so a new version can be offered without needing a restart before it is noticed.
- The app ships with real publisher metadata, so the installer and the running app identify themselves properly instead of looking like an unknown program.
- User-facing text was cleaned up to use plain ASCII punctuation, so labels and messages render the same on every system.

### Internal
- Release run summaries, SmartScreen install documentation, workflow run titling, and backend submodule updates.

---

## 0.1.1 (patch, beta) - 2026-08-15

This release has no user-facing changes.

### Internal
- A release-plumbing version reclaimed after a cancelled run.

---

## 0.1.0 (patch, beta) - 2026-08-15

The first release of RoverTools Smart Clipboard. Copy text, images, or files on one device and reach them from the rest, keep notes alongside your clips, and share with other people, all end-to-end encrypted so the server only ever holds data it cannot read.

### New
- Clipboard history captures whatever you copy - plain text, rich text, images, and files - and keeps it in a searchable timeline you can sort, filter, and group by day.
- Pin the clips you want to keep around, and clear the rest without losing the pinned ones.
- Sort clips and notes into your own groups, with bulk actions to pin, group, or remove many at once instead of one at a time.
- A built-in notes editor sits next to your clipboard, with rich text, task lists, headings, and its own grouping and bulk actions.
- Copy and paste popups let you grab or drop an item from a small window reachable by global hotkeys, without switching to the main app.
- Encrypted cloud sync carries your history and notes across your devices, with the most recent change winning a conflict. All encryption happens on your device, so the server stores only ciphertext it cannot read.
- Shared spaces let you share clips and notes with other people, with each space's key wrapped individually for every member so only members can read what is shared.
- The app runs on Linux as well as Windows, including keystroke injection and cursor-placed popups on both X11 and Wayland.
- In-app updates download and install a new version for you, so you never have to track down and run an installer by hand.
- Local storage is durable: writes survive a crash, and the app tells you when the disk refuses a write instead of quietly losing your data.

### Internal
- Foundational sync, cryptography, and backend work behind the first release.
