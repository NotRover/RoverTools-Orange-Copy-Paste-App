# RoverTools' Orange Copy Paste - Client Architecture

A Tauri v2 + React desktop clipboard manager for **Windows, macOS and Linux** with real-time monitoring, global hotkeys, multi-window popups, and optional cloud sync with end-to-end encryption.

**Owns:** how this app works inside. Windows and runtime, app state, Tauri commands and
events, local persistence, the capture pipeline, and the client half of the sync engine -
what it does with what it receives.
**Not here:** the wire contract itself. Routes, payloads, DDL, socket-event shapes and the
crypto envelope live in `orange-copy-paste-clipboard-backend/docs/architecture.md`;
who-may-do-what in the root `docs/permissions.md`; cross-component invariants in the root
`docs/architecture.md`; what the app looks like, and the shared controls, in
[`design.md`](design.md). Restating a payload here creates a second contract that nothing
keeps true.

**Names:** a **group** is `group` in code and a **label** is `label`; until app 0.7.1 they were `space` and `group`. See
the root `docs/architecture.md`, "Names in the app and in code".

---

## 1. High-Level Overview

```mermaid
flowchart TB
    subgraph tauri["Tauri Process - Rust core"]
        watcher["Clipboard Watcher<br/>220ms poll"]:::proc
        hotkeys["Hotkey Handlers<br/>Ctrl+Shift"]:::proc
        popupwin["Popup Windows<br/>copy / paste"]:::proc
        appstate[["AppState<br/>History (Mutex), suppress_flag"]]:::state
        ipc{{"Tauri IPC Bridge"}}:::bridge
        sync["SyncClient, background runtime<br/>HTTP push/pull, WebSocket,<br/>crypto (AES, X25519), outbox"]:::proc
    end

    subgraph views["Webview windows — React"]
        direction LR
        main["Main Window<br/>920x560"]:::view
        copyp["Copy Popup"]:::view
        pastep["Paste Popup"]:::view
    end

    backend[("FastAPI Backend<br/>cloud, optional")]:::ext

    watcher ==> appstate
    hotkeys ==> appstate
    popupwin ==> appstate
    appstate ==>|"events + commands"| ipc
    ipc ==> main
    ipc ==> copyp
    ipc ==> pastep
    appstate <==> sync
    sync -.->|"HTTPS + WSS"| backend

    classDef proc fill:#1b1b1b,stroke:#9a9a9a,stroke-width:1.5px,color:#fafafa
    classDef state fill:#20140f,stroke:#ff3e1c,stroke-width:2px,color:#fafafa
    classDef bridge fill:#161616,stroke:#6f6f6f,color:#e4e4e4
    classDef view fill:#141414,stroke:#4d4d4d,color:#cfcfcf
    classDef ext fill:#141414,stroke:#4d4d4d,stroke-dasharray:5 3,color:#cfcfcf
```

The app runs as a single Tauri process with five webview windows: main, splash, and the three popups in the diagram (see section 5.1). Linux has three: no splash and no notification window (see section 8.1). The Rust backend owns all clipboard operations, history storage and OS integrations. The React frontends call Tauri commands (request/response) and listen for events (push notifications). The `SyncClient` runs in a dedicated background Tokio runtime and is optional: the app works fully without it.

---

## 2. Tech Stack

### 2.1 Backend

| Component                    | Version | Purpose                                                                        |
| ---------------------------- | ------- | ------------------------------------------------------------------------------ |
| Tauri                        | 2       | App framework, windowing, IPC                                                  |
| tauri-plugin-global-shortcut | 2       | Copy and paste popup shortcuts, user-set; default Ctrl+Shift+C / Ctrl+Shift+V (Cmd+Shift on macOS) |
| tauri-plugin-autostart       | 2       | Launch on OS startup                                                           |
| arboard                      | 3       | Cross-platform clipboard (text, images, file lists, HTML); bypassed on Windows for everything but text |
| windows-sys                  | 0.59    | Win32 APIs (clipboard formats, key simulation, monitors) - Windows only        |
| core-graphics, objc2-app-kit | 0.25, 0.3 | macOS only: CGEvent keystrokes and cursor, NSScreen work areas, NSPasteboard change count, app hide/unhide |
| image                        | 0.25    | PNG encode/decode for clipboard images                                         |
| base64                       | 0.22    | Data-URL encoding                                                              |
| parking_lot                  | 0.12    | Mutex without poisoning                                                        |
| serde + serde_json           | 1       | Serialization for IPC and settings persistence                                 |
| rmp-serde                    | 1       | MessagePack binary serialization for history persistence                       |
| reqwest                      | 0.12    | Async HTTP client for sync push/pull (rustls TLS, JSON) - **sync module only**     |
| tokio-tungstenite            | 0.24    | Async WebSocket client for realtime events - **sync module only**                  |
| argon2                       | 0.5     | Argon2id key derivation for User Master Key (UMK) - **sync module only**           |
| aes-gcm                      | 0.10    | AES-256-GCM content encryption/decryption - **sync module only**                   |
| x25519-dalek                 | 2       | X25519 ECDH for multi-device key exchange and group key wrapping - **sync module only** |
| keyring-core                 | 1       | OS credential store for the device private key and cached Supabase session, with one crate per system: `windows-native-keyring-store`, `apple-native-keyring-store`, `zbus-secret-service-keyring-store` - **sync module only** |

> **Auth is delegated to Supabase.** The backend runs on **Supabase Auth (GoTrue) +
> Supabase Postgres**. The client runs sign-up, login, refresh, email verification and
> password reset against Supabase directly. It then attaches the Supabase access token
> to backend calls. The backend issues no JWT and has no `/auth/login` or
> `/auth/refresh` route. The sync module talks to GoTrue over REST (`sync/supabase.rs`).

### 2.2 Frontend

| Component       | Version | Purpose                             |
| --------------- | ------- | ----------------------------------- |
| React           | 19.1    | UI framework                        |
| TypeScript      | 5.8     | Type safety                         |
| Vite            | 7       | Build tool (multi-page)             |
| @tauri-apps/api | 2       | IPC (commands + events)             |
| Vanilla CSS     | - | Styling (CSS variables for theming) |

---

## 3. Project Structure

```filetree
src-tauri/
├── src/
│   ├── main.rs                 # Process entry point
│   ├── lib.rs                  # App builder, setup, Tauri command registration
│   ├── health.rs               # Panic hook, liveness watchdog, atomic writes for the files that remain
│   ├── logging.rs              # The app log: every `log` record to app.log in the log folder, rotated by size
│   ├── folders.rs              # Where the data and log folders are, checking a new one, moving the data there
│   ├── setup/                  # The window the Windows installer shows, and the install it runs (section 7.4)
│   ├── updater.rs              # Signed self-update: check, download, install
│   ├── clock.rs                # One clock for the whole product: every timestamp is read here
│   ├── settings_file.rs        # settings.json reader (tolerates transient Windows sharing violations)
│   ├── storage/                # app.db: the one SQLite database every store writes through to
│   │   ├── mod.rs              # Db re-export, DB_FILE
│   │   ├── db.rs               # One connection behind a mutex; read/write helpers that feed the health notice
│   │   ├── schema.rs           # Tables, indexes, PRAGMA user_version migrations
│   │   └── import.rs           # One-time import of the pre-SQLite files, each retired with a .migrated suffix
│   ├── clipboard/
│   │   ├── mod.rs              # Module re-exports
│   │   ├── commands.rs         # Tauri command handlers (get_history, copy, paste, etc.)
│   │   ├── history.rs          # ClipboardEntry, ClipboardHistory, write-through to the entries table, image files
│   │   ├── files.rs            # CF_HDROP read/write (Windows file clipboard)
│   │   ├── html.rs             # CF_HTML read/write (rich text clipboard)
│   │   ├── image.rs            # Multi-format image clipboard read/write
│   │   └── thumbs.rs           # Card-sized image copies, served over thumb://
│   ├── notes/
│   │   ├── mod.rs              # Module re-exports
│   │   ├── commands.rs         # Tauri command handlers (get_notes, create/update/delete, groups)
│   │   └── store.rs            # Note model + write-through to the notes table
│   ├── notifications/          # Notification centre (bell popout)
│   │   ├── mod.rs              # Module re-exports
│   │   ├── commands.rs         # list/refresh/mark-read/dismiss; reconciles invites with the server
│   │   └── store.rs            # Notification model + write-through to the notifications table, read TTL, cap
│   ├── reminders/              # Links to come back to at a chosen time
│   │   ├── mod.rs              # The offer on copy, the due sweep, what the popup shows
│   │   ├── links.rs            # Which copied links get the offer
│   │   ├── commands.rs         # Create, change, finish, open; show and close the popup
│   │   └── store.rs            # Reminder model + write-through to the reminders table
│   ├── sync/                   # Cloud sync module (optional, runtime-gated)
│   │   ├── mod.rs              # SyncClient init, background Tokio runtime
│   │   ├── client.rs           # reqwest HTTP client, Bearer + X-Device-Id injection, 401 refresh
│   │   ├── supabase.rs         # Supabase Auth (GoTrue): login, signup, refresh, recover, PKCE
│   │   ├── oauth.rs            # Google sign-in: loopback redirect server (ports 53170-53172)
│   │   ├── device_id.rs        # Stable per-machine device fingerprint (not identity) and the machine's name
│   │   ├── ws_listener.rs      # WebSocket connection, event dispatch to Tauri event system
│   │   ├── tls.rs              # TLS for the sync server: public roots, or a pinned certificate
│   │   ├── developer.rs        # Developer options: backend profile, connection test, status
│   │   ├── outbox.rs           # sync_outbox table: items the server still has to hear about
│   │   ├── courier.rs          # Puts waiting pushes into requests
│   │   ├── conflict.rs         # Merges two devices' changes to one item
│   │   ├── trace.rs            # Trace log lines and the queue of receipts
│   │   ├── catalogue.json      # Copy of the backend's src/tracing/catalogue.json, checked by a test
│   │   ├── limits.rs           # Limits the server sends, held to the app's own ranges
│   │   ├── pending_work.rs     # sync_work table: downloads under way
│   │   ├── id_map.rs           # client_id -> server_id map (sync_entries table)
│   │   ├── sync_state.rs       # Connection/status state shared with the UI; the durable part in kv
│   │   ├── saved_groups.rs     # The group list as last read, shown at launch (kv)
│   │   ├── signed_sync.rs      # Signed sharing: requests and saved rows around vault/
│   │   ├── account_move.rs     # Moves an account's items from format 2 to format 3
│   │   ├── vault/              # Every decision about signed items, members and identities. No network, no disk
│   │   ├── signed_objects/     # The bytes of format 3: signing, checking, wrapping. See its FORMAT.md
│   │   ├── crypto.rs           # password split (Argon2id + HKDF), UMK envelope, AES-256-GCM, X25519
│   │   ├── types.rs            # Wire types mirrored from the backend contract
│   │   ├── commands.rs         # Tauri commands: sync_login, sync_logout, sync_now, etc.
│   │   └── config.rs           # Server/Supabase endpoints, transport rule, developer keys
│   ├── runtime/
│   │   ├── mod.rs              # Module re-exports
│   │   ├── clipboard_watcher.rs # Background polling thread (220ms)
│   │   ├── hotkeys.rs          # Popup shortcuts: registration, on/off switches, handlers
│   │   ├── notifications.rs    # Copy/paste notification toast logic
│   │   ├── os_notify.rs        # OS desktop toast, distinct from the in-app popup
│   │   ├── popup_windows.rs    # Window creation, show/hide, focus handlers
│   │   ├── commands.rs         # Window control commands (close/resize popups)
│   │   ├── tray.rs             # System tray icon and menu
│   │   ├── webview_memory.rs   # Lowers the main webview's memory target while hidden
│   │   ├── webview_runtime.rs  # Windows: checks for WebView2 before any window, offers to install it
│   │   ├── platform/
│   │   │   ├── mod.rs           # cfg-gated module selection + cross-platform popup_position(), position_at()
│   │   │   ├── windows.rs      # Win32: key simulation, cursor, monitors, DPI
│   │   │   ├── macos.rs        # CGEvent / NSScreen: key simulation, cursor, work areas, pasteboard count, app hide
│   │   │   └── linux.rs        # xdotool/wtype: key simulation; cursor and monitors via tao/GDK
│   │   └── window_state.rs     # Saved window geometry (position, size)
│   └── state/
│       ├── mod.rs              # Re-exports
│       ├── app_state.rs        # AppState (shared history + flags)
│       └── popup_state.rs      # Popup dimensions, event payload structs
├── Cargo.toml
├── tauri.conf.json
└── capabilities/default.json

src/
├── types.ts                    # Shared types (ClipboardEntry, AppScreen, helpers)
├── labelNames.ts               # Rules for a label's name, used wherever one is added
├── design/                     # Named colors and sizes, shared controls, gallery page (see `design.md`)
├── hooks/                      # Shared React hooks (see "Shared Hooks" below)
├── components/
│   ├── app/
│   │   ├── index.html          # Main window HTML entry
│   │   ├── App.tsx             # Root component, state management, event listeners
│   │   ├── App.css
│   │   ├── sidebar/            # Navigation sidebar
│   │   ├── title-bar/          # Window title bar and its minimize, maximize and close buttons
│   │   ├── clipboard-screen/   # Main history view (tiles/list, day groups; only nearby cards mounted)
│   │   │   ├── bulk-actions/   # Multi-select actions bar
│   │   │   ├── label-manager/  # Label CRUD card
│   │   │   ├── search-filter/  # Search + filters panel
│   │   │   ├── entry-viewer/   # One entry opened (EntryViewer); entryView.tsx is shared with Groups
│   │   │   └── entry-card/     # Entry cards (EntryCard, CardContent, ChipBar, VideoPlayer)
│   │   ├── topbar/             # Sort/layout/filter/group controls (shared)
│   │   ├── view-toolbar/       # Head, zoom and popover of an opened item (entry/group item/note)
│   │   ├── notes-screen/       # Notes UI (editor-engine, list, filters, groups)
│   │   ├── reminders-screen/   # Links to come back to: due, upcoming, done
│   │   ├── groups-screen/      # Groups: shared feed + group management/settings
│   │   ├── account-screen/     # Sync auth, cloud sync mode, devices/presence, storage
│   │   ├── settings-screen/    # User preferences + Cloud Sync controls
│   │   ├── guide-screen/       # Picture guide to the features, and the popup keys
│   │   ├── walkthrough/        # The video a new install opens with
│   │   ├── card-menu/          # Right-click context menu (portal)
│   │   ├── notifications/      # Notification centre popout (bell)
│   │   ├── status-pill/        # Entry count summary bar
│   │   ├── update-banner/      # In-app update prompt (check/download/install)
│   │   ├── toast/              # In-app toasts (undo clear, sync notices); the close timer is armed once per mount
│   │   └── tooltip/            # Tooltip portal
│   ├── common/                 # Shared components (ConfirmDeleteDialog, VirtualColumns, SteadyScroll, BackToTop, scrollTracker, scrollPill)
│   ├── entry-types/            # EntryTypePill (shared type badge)
│   ├── splash/                 # SplashScreen (startup)
│   ├── copy-popup/
│   │   ├── copy-popup.html     # Copy popup HTML entry
│   │   ├── CopyPopup.tsx       # Copy confirmation popup: its state, keys and window
│   │   ├── CopyPopupView.tsx   # How it looks, in its four layouts
│   │   ├── copyPopup.css
│   │   └── copyPopupView.css
│   ├── popup-parts/            # What both popups draw alike, and the page of their windows
│   ├── notifications/
│   │   ├── notification.html   # Copy/paste notification HTML entry
│   │   ├── Notification.tsx    # Notification component ("Copied"/"Pasted")
│   │   └── notification.css
│   ├── link-popup/             # Reminder popup: the offer for a copied link, and a due reminder
│   └── paste-popup/
│       ├── paste-popup.html    # Paste popup HTML entry
│       ├── PastePopup.tsx      # Quick paste popup: its state, keys and window
│       ├── PastePopupView.tsx  # How it looks, in its four layouts
│       ├── pastePopup.css
│       └── pastePopupView.css
```

---

## 4. Rust Backend

### 4.1 Entry Point & Setup

**`main.rs`** - Minimal entry: calls `lib::run()`.

**`lib.rs`** - Orchestrates the entire startup sequence:

1. **`kill_previous_instance()`** - Terminates a running copy so its global hotkeys are released. It runs only in a debug build or on the app's own restart (update or health recovery). A plain relaunch or a `--trigger`/deep-link launch is forwarded to the running instance by the single-instance plugin instead. On Windows it uses `tasklist`/`taskkill`; on macOS and Linux, `pgrep`/`kill -9`. It waits first: see [Shutdown and the rotation window](#shutdown-and-the-rotation-window).
   Right after it, `folders::settle` finishes a move of the data folder and makes sure the folder is there (section 7.3).
2. **`create_shared_history()`** - Creates `Arc<Mutex<ClipboardHistory>>`.
3. **`AppState { .. }`** - `run()` builds `AppState` inline from the shared history and suppress flag.
4. **`setup_runtime()`** - Called inside `tauri::Builder::setup`:
   - Configures the images directory (`{app_data}/images/`) for on-disk image storage
   - On the first launch, writes the settings a new install starts with and turns on Run on
     startup (`first_launch.rs`): Start minimized, Close to system tray and Install
     automatically are on. They still count as off when unset, so an update changes nothing
     for an app already in use. The window shows on that launch all the same
   - Opens `{app_data}/app.db` (`storage::Db::open`; when the file will not open, an
     in-memory database stands in for the session and the log says so), imports any
     pre-SQLite files once (section 7.2), then loads history, notes and notifications
     from their tables
   - Creates popup windows (hidden, off-screen)
   - Registers the popup shortcuts from `settings.json` (`hotkeys.rs`; defaults Ctrl+Shift+C, Ctrl+Shift+V)
   - Starts clipboard watcher thread
   - Starts the liveness probe thread: every 2s it takes and releases every store lock, then `health::beat()` (section 4.8)
   - Sets up main-window focus handler (auto-hides popups)
   - Restores saved window geometry
   - Starts window move/resize tracking
   - Starts cloud sync, if it was enabled when the app last quit, through
     `sync::commands::get_or_create_client_with`, the same helper the commands
     use. **Why:** building a `SyncClient` is only half of starting sync; the
     other half is the background-pull and reminder loops. A second construction
     path could skip those loops, and nothing would start them later: every
     command that would returns the client this path already installed.
5. Registers all Tauri command handlers.
6. Hooks `WindowEvent::Destroyed` on the main window to `exit(0)` the entire process.

#### Shutdown and the rotation window

The **rotation window** is the gap between spending a refresh token and writing its
replacement to the keychain. GoTrue revokes a refresh token the moment it is presented,
so during that gap the account's only live credential exists in memory alone.

`sync::client::RotationGuard` marks the window. Two places enter it, the two places a
token is spent: `refresh_access_token`, and the restore path in `sync/mod.rs`, which
bypasses `refresh_lock` entirely. The guard increments a process-wide count and writes a
marker file naming this pid under the temp directory.

| Exit path | What it does |
|---|---|
| Tray quit, window close, any `AppHandle::exit` | `RunEvent::ExitRequested` prevents the exit once, drains on a worker thread (sync work first, see below, then the rotation), then re-issues it. Two latches - one for "the drain is running", one for "this exit is ours" - because there are two independent sources of the event and the drain re-issues it; collapsing them gives either a skipped drain or an app that cannot be quit. |
| `health_restart_app` | Drains and flushes before it asks for the restart (`flush_for_restart`). A restart carries its own exit code and the runtime ignores an objection to it, so there is nothing to prevent. The command is async and runs the drain on a blocking thread, so the main thread stays free; the restart is then asked for off the main thread, which delivers `ExitRequested` (code `RESTART_EXIT_CODE`) and `Exit`. |
| `updater_install` | Drains and flushes **before** `install()`, the same way. On Windows the plugin ends this process from inside that call, so anything after it never runs. An install that fails hands sync back (`resume_after_failed_restart`) and shows the window again if the drain hid it. |
| Being force-killed by a relaunch | The victim gets no say, so the *killer* waits: `wait_out_rotation` polls the marker file and holds off while it names a process it is about to kill. A marker abandoned by a crash names a pid that is not a victim, so it costs one file read rather than the wait. |

`EXIT_DRAIN_MS` (3s) bounds the rotation wait on all four paths. It is sized from the
keychain write's own retry ladder. After a sync wait (below) it gets what is left of that
wait's budget, if that is less. On a timeout the exit goes ahead, and the log
records it.

**Running sync work** (`drain_sync_work`). A quit or restart also waits for uploads and
blob downloads that are already running:

- `SyncClient::begin_quit` first, so nothing new starts. A download that comes due after
  it is written to the pending-work record (section 4.6). A push that comes due, or is
  still waiting for its slot, keeps its outbox row, which the next launch sends.
- Nothing running: no wait, no window change.
- Otherwise the main window hides at once and the app's own toast reads "Finishing
  sync". The note under it says the app will close, or restart, in a few seconds. The
  toast shows whatever the notification settings say, and stays up until the app exits.
- `SYNC_DRAIN_MS` (10s) bounds the sync wait and the rotation wait together. What is
  still running then is already named in the pending-work record, so the exit prune
  keeps its entry and the next launch runs it. The log records the timeout.
- Opening the app again during a quit's wait calls the quit off (`QUIT_CANCELLED`): the
  wait ends, sync starts again, the toast goes and the window comes back. A restart's
  wait cannot be called off.
- A restart's `Exit` skips the Keep-history-off prune (`prune_unkept_on_exit`), so it
  drops nothing.

**Why:** an entry can be in the middle of its upload, or of the download that brings it
here, when the user quits. With Keep history off, that entry had nothing yet to keep it,
so the exit dropped it. The wait lets most transfers finish; the record covers the rest.

**Limit.** Part of the window stays open. It opens the moment GoTrue commits, inside an
await that no exit hook can reach. If the process dies while the response is in flight,
the replacement token never existed locally. Only a write-ahead marker would close that
part, and it would change what the next launch may conclude from a rejected token.

**Why:**

- A process that ends inside the window leaves the keychain holding a token the server
  has already thrown away. The next launch cannot tell that apart from a session that was
  genuinely revoked, so every way the process can end has to know about the window.
- The 3s budget follows the keychain retry ladder so that a rotation about to succeed is
  not cut off one step from the end.
- A timeout never holds the exit: an app that cannot be quit is a worse bug than a
  session the user has to sign into again.

### 4.2 State Management

```
AppState
├── history: Arc<Mutex<ClipboardHistory>>   ← shared across all threads
├── suppress_next_capture: Arc<AtomicBool>  ← prevents watcher re-capturing
├── keep_history: Arc<AtomicBool>           ← cached mirror of the setting, default on; read at exit
├── close_to_tray: Arc<AtomicBool>          ← hide to tray instead of quitting
├── os_notifications: Arc<AtomicBool>       ← may also raise an OS toast while unfocused
├── start_minimized: Arc<AtomicBool>        ← start hidden (minimized to tray)
├── notification_enabled: Arc<AtomicBool>   ← master toggle for copy/paste notifications
├── notif_copy: Arc<AtomicBool>             ← show notification on copy action
├── notif_paste: Arc<AtomicBool>            ← show notification on paste action
├── autosave: Arc<AtomicBool>               ← auto-add "Saved" label to new entries, default on
├── move_repeats: Arc<AtomicBool>           ← a repeat copy moves its entry to the top, default on
├── show_splash: Arc<AtomicBool>            ← show the startup splash on launch
├── splash_updating: Arc<AtomicBool>        ← splash is mid auto-update; holds its close timer
├── active_clipboard_ids: Arc<Mutex<Vec<String>>> ← IDs of the entries in the OS clipboard (several after a bulk copy)
├── notes: Arc<Mutex<NoteStore>>            ← shared notes store
├── notifications: Arc<Mutex<NotificationStore>> ← notification centre feed
├── sync_client: Mutex<Option<Arc<SyncClient>>> ← None when sync disabled or not yet authed
└── ui_view: Arc<Mutex<UiView>>             ← the screen and group the user is looking at
```

**`AppState`** is managed by Tauri and injected into every command handler via `State<'_, AppState>`. The same `Arc` references are also held by the clipboard watcher thread and the hotkey handler closures.

**Suppress flag**: When `copy_entry`, `paste_entry`, or the copy shortcut write to the OS clipboard, they set `suppress_next_capture = true`. The next watcher poll sees this, clears it, and skips capture - preventing duplicate entries.

**Entry size** is capped; entry count is not. `MAX_TEXT_BYTES` (4 MiB) bounds one
text, rich-text or file-list entry. Image content is a path to a file on disk and is
exempt.

- **Where it is enforced.** At the three places an entry can enter memory:
  - `read_clipboard_capture` at capture. On Windows it measures the OS handle first, so
    an oversized payload is never decoded into the process.
  - `upsert_synced` on the sync merge.
  - `drop_oversized` on load, which prunes a history file written before the cap existed.
- **A refused capture always shows the app's own toast,** whatever the notification
  preferences say.
- **The cap sits well above the sync limit** (`Limits::inline_bytes` in `sync/limits.rs`).
  An entry between the two is kept locally and marked local-only.

**Why:**

- An entry is copied several times on its way to the user: into the store, into each
  webview that shows it, into its row on every write, and into ciphertext when sync
  pushes it. An unbounded entry is an unbounded multiple.
- The toast ignores preferences because the only other sign of a refused capture is the
  item's absence.
- What this app holds locally and what a cloud row may weigh are different questions,
  and history is useful without sync.

**History keeping.** Every mutation writes its own rows to the `entries` table as it
happens (section 7.1), so the database always holds everything in memory, whatever
`keep_history` says. The setting decides one thing: what the final exit drops.

| `keep_history` (per device) | What the exit does |
|---|---|
| On (the default) | Nothing. Every entry stays. |
| Off | `prune_unkept_on_exit` (`lib.rs`) drops every entry that is not pinned or Saved and that this device's sync records do not name: `SyncClient::keep_keys`, or with no client the same tables read directly (`keep_keys_in_db`). That is the id map's rows, shares waiting for a group key and items received from a group (`IdMap::keep_keys`), outbox rows except refusals the user dismissed, pushes in flight, and the pending-work record. A record that will not read keeps everything. |

- **Nothing caps the entry count.** `MAX_TEXT_BYTES` bounds a single entry (above).
- **Turning Keep history back on loses nothing.** The table holds every entry already;
  only an exit with the setting off ever removes one.
- **Files go only with their entry.** An image or received-files folder is queued in
  `gone_files` when its entry is removed and deleted once the write that drops the row
  has landed, never for an id that is live again. A write that fails leaves the file
  for the next write that lands. Nothing scans `images/` for orphans.
- **With Keep history off, the final exit drops what nothing keeps.** Only
  `RunEvent::Exit` calls `drop_unkept`, so the entries it drops lose their rows and
  files together. A restart's exit drops nothing, since an update install can fail and
  return to the running app.
- **A file the clipboard still holds stays, with its entry.** `drop_unkept` keeps an
  entry whose file the system clipboard names (CF_HDROP, read by
  `files::clipboard_file_paths`) or a kept entry names, so no file is left that nothing
  points at. A clipboard that will not read may hold anything, so that exit drops
  nothing.
- **The keep set is read under the history lock.** Every merge writes the id_map row
  before the entry reaches history, and every upload or download is in the pending-work
  record from before it starts until after its row is written, so no entry can be in
  history with nothing naming it.
- **The cursor never runs ahead of the database.** Every merge writes its rows before
  `last_server_ts` moves past it (section 6.3).

**Why:** a device that holds less than its sync record says it pulled cannot tell
"deleted" from "never written", and the delta pull never offers those rows again. Each
default on a keep-or-drop path falls to keep: dropping what the user expected to keep
cannot be undone, keeping extra entries can (bug #31 in `docs/bugfix-history.md`).

### 4.3 Clipboard Module

#### `history.rs` - In-Memory History Store

```
ClipboardEntry {
    id: String            ← UUIDv4, generated at capture; doubles as the cross-device client_id
    kind: EntryKind       ← Text | Image | File | Html
    content: String       ← plain text / file path (images) / newline-delimited paths / html---PLAINTEXT---text
    timestamp: u64        ← Unix ms
    pinned: bool
    labels: Vec<String>   ← user-defined labels (e.g. "Saved")
    name: Option<String>  ← display name (e.g. "Image Mar 17, 2:45 PM" for images)
    content_hash: Option<u64> ← session-only dedupe hash; #[serde(skip)], not persisted
}
```

> **Sync note:** per-entry sync state is *not* stored on the entry. It lives in the id map and the outbox (both in `app.db`), and the UI reads it via the `sync_get_entry_states` command (`useEntrySyncStates()`), gated by the `show_sync_badges` setting.

**`ClipboardHistory`** is a `Vec<ClipboardEntry>` with most-recent-first ordering:

| Method                              | Behavior                                                  |
| ----------------------------------- | --------------------------------------------------------- |
| `push(entry)`                       | Prepend, externalising an inline image. No count cap      |
| `capture(entry, move_repeats)`      | Take a capture: `Unchanged` if the top entry matches (kind + content); with `move_repeats`, `Moved` if an older entry matches (it takes the capture's timestamp, keeps its id, pin, labels and title, and moves to the top); else `Added` |
| `top_matches(entry)`                | Whether the newest entry holds this content, taking no copy |
| `drop_oversized()`                  | Drop entries past `MAX_TEXT_BYTES`, returning their sizes  |
| `top(n)`                            | First N entries                                           |
| `find(id)` / `find_mut(id)`         | Lookup by ID                                              |
| `pin(id)` / `unpin(id)`             | Toggle pinned flag                                        |
| `remove(id)`                        | Delete by ID                                              |
| `clear()`                           | Remove every entry that is not pinned or Saved; returns each removed (id, timestamp) for its tombstone |
| `set_labels(id, labels)`            | Replace the label list for an entry                      |
| `add_label(id, label)`              | Add a single label (no duplicates)                    |
| `purge_label(label)`                | Remove a label from every entry that has it           |
| `rename_label(old, new)`            | Rename a label across all entries                     |
| `remove_label(id, label)`           | Remove a single label from an entry                   |
| `pinned_entries()`                  | All pinned entries                                        |
| `all()`                             | Full history slice (most-recent first)                    |
| `set_images_dir(dir)`               | Configure the directory for on-disk image storage         |
| `upsert_synced(entry)`              | Insert or replace a merged entry by id; refuses one past `MAX_TEXT_BYTES` |
| `drop_unkept(also_keep, clipboard_refs)` | Drop the entries that are not pinned or Saved and that `also_keep` does not name, rows and files, unless the clipboard or a kept entry names the file; final exit only |
| `attach_db(db)` / `load_from_db()`  | Bind the store to `app.db` and read the `entries` table, newest first |
| `load_legacy(history, legacy, keep)` | Read `history.bin` and a pre-upgrade `pinned_entries.bin` once, for the import (section 7.2) |
| `merge_leftover(bytes)`             | Fold in a copy an older build set aside, by id, adding only what is missing; import only |

#### `commands.rs` - Tauri Command Handlers

> The `generate_handler!` / `invoke_handler` block in `src-tauri/src/lib.rs` is
> the authoritative registry of every Tauri command. The command tables in this
> document summarize it for reading and can lag behind it; when they disagree,
> `lib.rs` wins.

| Command                    | Signature                     | Description                                                                                          |
| -------------------------- | ----------------------------- | ---------------------------------------------------------------------------------------------------- |
| `get_history`              | `() -> Vec<ClipboardEntry>`    | Return full history (most-recent first)                                                              |
| `delete_entry`             | `(id) -> bool`                 | Remove entry, emit `clipboard:entry-deleted`                                                         |
| `clear_history`            | `() -> bool`                   | Remove every entry not pinned or Saved; tombstones exactly those                                     |
| `pin_entry`                | `(id) -> bool`                 | Pin entry (max 10), auto-save to disk                                                                |
| `unpin_entry`              | `(id) -> bool`                 | Unpin entry, auto-save to disk                                                                       |
| `copy_entry`               | `(id) -> bool`                 | Write entry to OS clipboard, set suppress flag, update active clipboard ID, show copy notification   |
| `open_external_url` | `(url) -> Result<()>` | Open a link in the default browser or mail app. Web and mail links only, and none that point back at this computer |
| `copy_entries`            | `(ids) -> bool`               | Copy a multi-entry selection as one clipboard payload (text block or one file drop) |
| `paste_entry`              | `(id) -> bool`                 | Write to clipboard, hide popup, simulate Ctrl+V, update active clipboard ID, show paste notification |
| `get_active_clipboard_ids` | `() -> Vec<String>`            | Return IDs of the entries currently in the OS clipboard (one, or a bulk copy's whole batch)          |
| `set_entry_labels`         | `(id, labels) -> bool`         | Set labels for an entry, auto-save; from the copy popup, on the entry it opened for, the send rules run once more; emits `clipboard:entry-updated` too when the Secret tag came or went |
| `entry_set_secret`         | `(id, secret) -> Result<ClipboardEntry, String>` | Add or remove the Secret tag (text and HTML only); returns the entry as a window may see it |
| `entry_reveal`             | `(id) -> Result<String, String>` | A secret's text (the plain part of HTML), for the window that asked to show it. The only path a secret's text takes to a webview |
| `secret_search`            | `(query) -> Result<Vec<String>, String>` | Ids of secrets whose hidden text contains `query`, ignoring case; an empty query matches none. Ids only, never text: `useSecretMatches` feeds them to the clipboard filter and the paste popup |
| `entry_set_label`          | `(id, label) -> Result<ClipboardEntry, String>` | Name an entry, or clear its name with an empty string (80 characters at most); a secret shows it as its title. Rewrites the row, emits `clipboard:entry-updated`, pushes the update |
| `secret_formats_get`       | `() -> SecretFormatsView`      | Whether detection is off, every built-in token format with whether it is on, and the user's own |
| `secret_formats_set`       | `(custom, disabled, off) -> Result<SecretFormatsView, String>` | Validate and store the user's formats, the built-ins switched off, and whether detection is off; applies at once, emits `clipboard:secret-formats-changed`, schedules a settings sync |
| `purge_label_from_entries` | `(label) -> bool`              | Remove a label from all entries                                                                  |
| `rename_label_in_entries`  | `(old_name, new_name) -> bool` | Rename a label across all entries                                                                |
| `bulk_delete_entries`      | `(ids) -> u32`                 | Delete multiple entries, returns count removed                                                       |
| `bulk_pin_entries`         | `(ids, pin) -> u32`            | Pin/unpin multiple entries (respects MAX_PINNED)                                                     |
| `bulk_add_label`           | `(ids, label) -> u32`          | Add a label to multiple entries                                                                      |
| `bulk_remove_label`        | `(ids, label) -> u32`          | Remove a label from multiple entries                                                                 |
| `get_setting`              | `(key) -> Option<Value>`       | Read a setting from `settings.json`                                                                  |
| `set_setting`              | `(key, value) -> bool`         | Write a setting; syncs in-memory caches for known keys (`sync_enabled`, `sync_server_url` included); a roaming key schedules a settings round |
| `get_image_file_preview`   | `(path) -> Option<String>`     | Small copy of an image file -> data-URL (source max 12 MB)                                            |
| `image_sizes`              | `(ids) -> Map<id, [w, h, blur]>` | Pixel size of each image entry, and its blur (see `thumbs.rs` below)                                |
| `check_missing_files`      | `(paths) -> Vec<String>`       | Returns paths that do not exist (used by paste popup before paste)                                   |
| `stat_files`             | `(paths) -> Vec<FileStat>`     | Per-path facts for a multi-file card: is-dir, size, item count, missing (batched)                    |

`get_image_file_preview` results are served from a bounded in-process **LRU cache**
(32 MB, keyed by path + mtime + length), so repeated previews across the grid and the
copy/paste popups do not re-read the file. See `src-tauri/src/clipboard/commands.rs`.

#### `notes/commands.rs` - Notes Command Handlers

| Command                  | Signature                     | Description                     |
| ------------------------ | ----------------------------- | ------------------------------- |
| `get_notes`              | `() -> Vec<Note>`              | Return all notes                |
| `create_note`            | `() -> Note`                   | Create a new blank note         |
| `update_note`            | `(id, title, content) -> bool` | Update note content/title       |
| `delete_note`            | `(id) -> bool`                 | Delete a note by ID             |
| `open_note_attachment` | `(sub, filename, reveal) -> Result<()>` | Open a note's file or image, or show it in its folder. `sub` is `images` or `files` |
| `pin_note`               | `(id) -> bool`                 | Pin a note                      |
| `unpin_note`             | `(id) -> bool`                 | Unpin a note                    |
| `set_note_labels`        | `(id, labels) -> bool`         | Replace note labels             |
| `purge_label_from_notes` | `(label) -> ()`                | Remove a label from all notes   |
| `rename_label_in_notes`  | `(old_name, new_name) -> ()`   | Rename a label across all notes |
| `save_note_image`        | `(bytes, ext) -> String`       | Save an image attachment; returns its stored path |
| `save_note_file`         | `(bytes, name) -> String`      | Save a file attachment; returns its stored path |
| `get_note_attachments_dirs` | `() -> NoteAttachmentDirs`  | Return the note image/file attachment directories |
| `export_note_text`       | `(text, filename) -> String`   | Export a note's plain text to a file |

**Internal helpers:**

- `read_clipboard_capture()` - Reads the OS clipboard in priority order: files -> HTML -> text -> images. On Windows that is CF_HDROP, CF_HTML, CF_UNICODETEXT and CF_PNG / registered formats / CF_DIB, each measured on the handle before it is read; on macOS and Linux arboard reads the file list, the HTML and the text, and only the post-read size check applies. Returns a `Capture`: `Entry`, `TooLarge` (over `MAX_TEXT_BYTES`) or `Nothing`. Every capture path goes through it.
- `write_entry_to_clipboard(entry)` - Writes a `ClipboardEntry` back to the OS clipboard. Text goes via arboard (with retry). Files go via CF_HDROP on Windows and arboard's file list elsewhere. **Images**: a file-backed image is written as a file on every platform, so the paste target gets the original bytes; an in-memory data URL goes through the Win32 API directly on Windows (`write_image_to_clipboard`, bypassing arboard) and through arboard's RGBA path on macOS and Linux.
- `open_clipboard_with_retry()` - Opens an arboard `Clipboard` handle in up to 6 attempts, 50ms apart, to ride out contention with the watcher thread or other apps.
- `set_active_clipboard_ids(app, ids)` - Replaces `active_clipboard_ids` in `AppState` and emits `clipboard:active-ids` to the frontend. `copy_entries` passes every entry of the batch. `set_active_clipboard_id(app, id)` is the one-entry form, called from `copy_entry`, `paste_entry`, the clipboard watcher and the copy shortcut handler.

#### `files.rs` - File Clipboard

Reads and writes file lists. On Windows through the `CF_HDROP` format with Win32 APIs; on macOS and Linux through arboard's file list (NSPasteboard file URLs, `text/uri-list`):

- **Read (Windows)**: `OpenClipboard` -> `GetClipboardData(CF_HDROP)` -> `DragQueryFileW` to extract paths.
- **Write (Windows)**: Build `DROPFILES` struct + UTF-16 filename block -> `GlobalAlloc` -> `SetClipboardData(CF_HDROP)`.
- **macOS / Linux**: `Clipboard::get().file_list()` and `Clipboard::set().file_list()`. There is no "is a file list present" probe short of reading it, so `any_file_format_available` reads.
- **Serialization**: File paths stored as newline-delimited strings in `ClipboardEntry.content`.

#### `html.rs` - Rich Text Clipboard

Reads and writes HTML. On Windows through the `CF_HTML` registered format; on macOS and Linux through arboard (`public.html`, `text/html`), which carries no header:

- **Read (Windows)**: Extracts the HTML fragment from the `CF_HTML` format header (StartFragment/EndFragment markers).
- **Write (Windows)**: Constructs a `CF_HTML` header with proper byte offsets and writes the fragment via Win32 APIs.
- **macOS / Linux**: `Clipboard::get().html()` and `Clipboard::set().html(html, Some(plain))`.
- On every platform the same `is_rich_content` test decides whether the HTML is worth a separate entry (tables, or images with real text); plain styled text falls through to the text capture.
- HTML entries store both the HTML fragment and a plain-text fallback separated by `\n---PLAINTEXT---\n`.

#### `thumbs.rs` - Card-Sized Images

Cards load `thumb://localhost/{entry id}` (`thumbSrc()` in `src/types.ts`) instead of the
original image. The webview decodes whatever file it is given at full size, so a list of
originals costs far more memory than the cards show.

- A request names an entry, never a path, so the protocol can only serve images that are
  in history.
- A thumbnail is at most 960 px wide. A very tall image is cropped to its middle, which is
  what the card shows of it.
- It is kept in `{app_data}/thumbs/{image file name}.thumb`. `warm()` makes the missing ones
  on one thread, starting 8 seconds after launch. A card that asks sooner gets its own made
  at once.
- Next to it is a `.blur` file: the image at 16 px, about 300 bytes. `image_sizes` sends it
  with the list, and a card shows it until the thumbnail has loaded. It is empty for a
  see-through image. `clipboard:image-blurs-ready` tells the lists that `warm()` made new ones.
- `reap_gone_files` deletes both files with their image.
- A small or animated image, or one in a format Rust does not decode, is served as the
  original.

The viewers and the paste popup's preview still load the original.

#### `image.rs` - Multi-Format Image Clipboard

**Reading** - tries formats in priority order:

1. **Registered custom formats**: `"PNG"`, `"image/png"`, `"image/jpeg"`, `"image/webp"`, `"image/bmp"`, `"JFIF"` - covers browsers, Snipping Tool, etc.
2. **CF_HDROP** - image file exposed as a shell file-drop.
3. **arboard fallback** - `CF_DIB`/`CF_DIBV5` for screenshots and classic Win32 apps.

Image data is first encoded as a `data:<mime>;base64,...` URL. On push to history, the image is written to its own file in the `images/` directory (named `{id}_{label}.{ext}`), and `content` becomes the absolute file path. The frontend displays file-backed images through Tauri's `convertFileSrc()` asset protocol.

**Writing (Windows)** - `write_image_to_clipboard(data_url)`:

Uses the Win32 API directly and bypasses arboard:

1. Decode base64 -> image -> RGBA pixels **before** opening the clipboard.
2. `OpenClipboard` in up to 10 attempts, 50ms apart.
3. `EmptyClipboard` -> write **CF_DIB** (BITMAPINFOHEADER + BGRA bottom-up pixel data) + registered **"PNG"** format.
4. `CloseClipboard`.

**Why:** arboard's internal proxy thread races the clipboard watcher on Windows and fails with OS error 1418.

**Writing (macOS/Linux)** - a file-backed image is handed over as a file (see `write_entry_to_clipboard`); a data URL uses `data_url_to_rgba()` to decode the image, then writes via arboard's `set_image()`, which does not have that race off Windows.

#### `secret.rs` - Secret Entries

A secret is an entry tagged with the reserved label `Secret` (`SECRET_LABEL`), reserved
in the UI like `Saved`. The tag rides in `labels`, so sync carries it inside the
entry's encrypted metadata and the server never learns which entries are secrets.

- **Hidden from every window.** `ClipboardEntry`'s `Serialize` is hand-written (an
  `EntryWire` borrow in `history.rs`) because serialisation is the IPC shape: a secret
  goes out with `content` empty and a `secret` hint (`SecretHint { token, prefix, tail }`).
  `prefix` and `tail` (last four) are set only for a single-line token of 20+ characters
  whose prefix names a known format; a private key (a PEM, OpenSSH or PGP block, or a
  PuTTY key file) gets a name and no characters; anything else, a password included, gets nothing, not even its length.
  `CopyPopupPayload` and the sync skip label follow the same rule. A plain entry
  serialises exactly as before.
- **Token formats.** `BUILTIN_FORMATS` (prefixes the issuer fixes and documents: code
  hosts, AI providers, cloud and hosting, payments, messaging, work tools, JWT) plus the
  user's own, from the roaming `secret_formats`
  setting (`FormatSettings { off, custom, disabled }`): a custom format adds a prefix or
  renames a built-in, `disabled` switches built-ins off, and `off` switches detection off,
  so every secret goes out with an empty hint and no copy becomes one by its text. The list in force lives in a
  process-wide cache (`ACTIVE`), longest prefix first so the most specific wins, filled
  at startup and replaced by `secret_formats_set` or a settings sync. Either emits
  `clipboard:secret-formats-changed`, and the main window re-reads history so every
  hint is recomputed. A stored value that does not parse or validate counts as the
  defaults.
- **Used without being shown.** Copy and paste go by id, so they read the text here.
  `write_entry_to_clipboard` and a bulk copy that includes a secret write plain text
  marked private (`write_private_text`: arboard's `exclude_from_monitoring` on Windows,
  `org.nspasteboard.ConcealedType` on macOS, `x-kde-passwordManagerHint` on Linux), so
  OS clipboard history and other clipboard tools leave it out.
- **Copied keys.** `ClipboardHistory::capture` tags a new copy Secret when `is_known_key`
  says so: it would get a token hint, and something after the prefix is a digit, so a name
  in code such as `npm_config_registry_url` is not taken for a key. Text the history
  already holds in view is left that way, since the user may have taken the tag off.
  Entries from before, and those that arrive by sync, are not looked at.
- **Password-manager copies.** `apply_password_manager_hint` runs on every fresh
  capture, in the watcher after the top-of-history dedupe and in the copy shortcut.
  `clipboard_marked_private` checks the conventions: Windows
  `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or
  `CanIncludeInClipboardHistory` = 0; macOS `org.nspasteboard.ConcealedType` or
  `TransientType`; Linux `x-kde-passwordManagerHint` from `wl-paste --list-types` or
  `xclip -t TARGETS` (GTK's clipboard belongs to the main thread). Marked text is
  tagged Secret, or with the setting off nothing is kept; a marked image or file list
  is never kept. A refused copy is remembered by hash (`LAST_REFUSED`), so Wayland's
  read-every-cycle does not re-check it every 220 ms. A repeat copy that comes in
  marked makes the moved entry a secret (`capture`); nothing unmarks one but the user.
- **Never shared by a rule.** `apply_send_rules` leaves a secret alone; a
  share the user made by hand still goes out, after the UI's confirmation.
- **Sealed on disk** whatever encryption at rest says (section 7.1).

- **Named by the user.** `entry_set_label` sets `label`, which a secret shows as its
  title in place of the token kind. It is part of the row, so it is sealed with the
  text, and it syncs in the entry's encrypted metadata.

Only text and HTML can be marked; any kind that arrives tagged is hidden. The UI side
is `components/entry-types/SecretContent.tsx`:

- `SecretMask`: redaction bars whose widths come from the entry id, never the text, with
  a known token's `prefix...tail` at the start of the first; `compact` is one bar for
  the paste popup row.
- `useSecretReveal` and the Show button: a click toggles, a press held past `HOLD_MS`
  (450 ms) peeks until release; the bars take the same pointer handlers. The text goes
  on Hide or unmount. `entry_reveal` is async and reads the history off the main
  thread.
- `SecretTitle`: the title, renamed in place by a double-click or the card menu's
  **Rename**.
- Search: a secret matches on its title in the UI and on its hidden text through
  `secret_search`; a card matched only on the hidden text says so ("Matches the hidden
  text") and stays masked.

**Search highlighting** (`hooks/useSearchHighlight.ts`) paints each match of the query
inside a root element with the CSS Custom Highlight API (`::highlight(search-hit)`,
styled in `App.css`). Nothing in the DOM changes, so it covers card text, sanitised HTML
previews and the notes editor alike, rescanning on mutation at most once a frame. Roots:
the clipboard screen (list or viewer) and the notes main area, the latter not while the
full-screen editor hides the search box. Skipped: `[data-no-highlight]`, inputs,
textareas; a match split across text nodes is not found. Text cards show a window
around the first match when it falls past the 160-character preview.

### 4.4 Notes Module

#### `store.rs` - Note Model and Storage

`NoteStore` keeps notes in-memory as `Vec<Note>` and writes each change through to the `notes` table in `app.db`.

`Note` fields:

- `id`, `title`, `content` (sanitised HTML)
- `created_at`, `updated_at`
- `pinned`
- `labels`

Notes are sorted by `updated_at` descending. A new note gets a UUIDv4 id. On load, a legacy numeric id counter is still advanced past any numeric ids in the file.

As with clipboard entries, per-note sync state is not a field on the note. It lives in the id map and the outbox, and the UI reads it through `sync_get_entry_states` (`useEntrySyncStates()`).

#### Persistence Behavior

- Every mutation writes the rows it touched inside the store method, under the store's
  own lock, then the database lock briefly (section 7.1).
- Notes are loaded from the table during startup in `setup_runtime`.

---

### 4.5 Notification Centre

One surface for everything the app has to tell the user, reached from the bell at
the bottom of the sidebar. `NotificationKind` has five values: `group_invite`,
`group_activity`, `sync_warning`, `announcement` and `reminder`. A new source adds
rows through one of them.

**The store records what the user was told, not the thing itself.**

- A `group_invite` notification carries the `invite_id` in its opaque `data` map.
- `notifications_refresh` re-reads the server's invite list and retires any row that
  is no longer pending: `resolved` becomes `"Joined"`, `"Declined"` or
  `"No longer available"`. The row stays as history and drops its buttons.
- Signed out, refresh does nothing and empties nothing: the feed is whatever the last
  sign-in left.
- Ids derive from the source (`invite:<invite_id>`), so the same server row ingested on
  every reconnect updates one record instead of stacking copies.
- `upsert` preserves the existing `read` flag and `created_at`.

**Why:** an invite lives on the server, and can be answered on another device, revoked,
or expire while this one is closed. A refresh must never push a row the user has already
seen back to the top as if it were new.

| Command | Purpose |
|---------|---------|
| `notifications_list` | Whole feed, newest first |
| `notifications_unread_count` | Badge count |
| `notifications_refresh` | Reconcile against the server (async) |
| `notifications_mark_read` / `notifications_mark_all_read` | Read state |
| `notifications_dismiss` / `notifications_clear_read` | Removal |
| `notifications_image` | A notice's picture, as a data URL. Fetched when the notice is opened, never stored |

Event `notifications:changed` (no payload) fires on every real change, so the
badge and an open popout re-read together. Read rows age out after 30 days, and
unread rows are exempt from that sweep. The feed is capped at 500 rows. Signing in
as a different account clears the feed in `finalize_session`, because invites are
addressed to a person.

**What raises a notification**

| Source | Kind | Where |
|--------|------|-------|
| An invite addressed to this user | `group_invite` | `notifications_refresh`, reconciled against `GET /api/v1/invites` |
| Someone joined or left a group, or a group was deleted | `group_activity` | `SyncClient::handle_membership_changed`, off the `group:membership_changed` socket event |
| An invite this user sent was accepted or declined | `group_activity` | `SyncClient::note_invite_answered`, off `invite:updated` |
| Somebody used a code or a join link on a group this user may approve | `group_invite` | `SyncClient::note_join_requested`, off `group:join_requested`. Raised only when `i_can_approve`, keyed on the request id so a replayed event cannot double-report. |
| A group became readable (its key arrived) | `group_activity` | `SyncClient::note_group_readable`, in `reconcile_groups`. Gated on `SyncState::groups_announced` - the keyring is memory-only, so the in-memory map cannot tell "just gained access" from "just launched". See bug #16. |
| A join request this user made was approved | `group_activity` | `SyncClient::note_join_approved`, off `group:join_decided`. A decline raises nothing loud - the row stops showing as pending. |
| A group owner removed something this user shared there | `group_activity` | `SyncClient::note_entry_taken_down`, in `drop_group_entry` |
| The server refused an item | `sync_warning` | `note_refusal` |
| Items sitting in the manual-mode queue | `reminder` | `remind_manual_queue_waiting`, on the reminder sweep |
| Blob storage past 90% | `reminder` | `remind_storage_nearly_full`, on the reminder sweep |
| The server said something | `announcement` (or whatever `kind` it names) | `SyncClient::pull_announcements` from `GET /api/v1/announcements`, and the `announcement:new` socket event |

Four rules the sources follow:

- **Your own actions are not news.** `note_membership_change` drops events whose
  actor is this user, who watched the screen change. Losing your *own* membership
  is the exception, and the reason the case exists. The payload cannot separate
  being removed from leaving, and missing a removal is worse than a redundant line
  after a deliberate leave.
- **Ids decide whether a row stacks or replaces.** A membership change is a
  distinct occurrence, so its id carries `now_ms()`. Everything else is keyed on
  the thing it is about (`invite-answered:<id>`, `group-removed:<group>:<type>:<client_id>`)
  so a replayed event cannot report it twice.
- **Bursts collapse to one row.** `note_refusal` can fire hundreds of times in a
  single push, so it uses `raise_rolling` on the fixed id `sync-skipped`. The one
  row carries the count and goes back to unread whenever the count moves.
  `clear_skipped` dismisses it; otherwise the centre would keep quoting a number
  the Account screen no longer shows.
- **A row always lands; the sound and toast are gated** (`AlertGate` in
  `notifications/mod.rs`). Nothing alerts for the first 20 seconds after launch
  (`mark_started` in setup), and one id may alert at most once per 30 seconds.
  **Why:** startup replays the world (outbox flush, reminder sweep, invite
  reconcile), and the rolling `sync-skipped` row moves once per refused item, so
  a launch with ten refused images opened with ten cues and ten toasts. The row
  still goes unread, so the badge carries what the gate kept quiet.
- **Reminders describe a state, not an event,** so they are true on every sweep
  and would nag. `reminder_id` folds the current day into the id, so the store's
  own idempotence does the rate limiting. Repeats inside a day land on the
  existing row, and `upsert` refreshes its count without re-alerting. Tomorrow
  gets a fresh row if the state still holds.

**Server-authored announcements** are the one notification the app does not
raise itself. They are also the one payload in the sync contract that arrives as
plaintext. They are the *service's* words, such as a maintenance window or a note
to one account, and never quote content the server would have had to decrypt.

- **Delivery is doubled.** A connected socket gets `announcement:new` at once, and
  `pull_announcements` hands the same rows to a device that was closed. Both key
  on `announcement:<id>`, so a second landing changes nothing. **Why:** the case
  that matters is a user who is not looking.
- **`SyncState::announcements_cursor` makes dismissing one stick.** The server
  keeps no per-user read state; it answers "what is newer than this". Asking for
  the same window twice would hand back rows the user had already cleared.
- **The cursor advances only *after* the rows are in the store,** so a crash
  between the two repeats a message rather than losing one.

- **A notice can carry a level, details, a picture and an end**, in the row's `data`
  (`level`, `details`, `image`, `expires_at`). `raise_announcement` builds the row for
  both ways of delivery, so the same notice is never a change that alerts again.
- **An unread notice shows by its level** (`components/app/notices/`). `important` puts
  `NoticeBar` under the title bar, `critical` opens `NoticeDialog`, which closes only by
  its button. Reading or closing one marks the row read, and that is the only state. Both
  stop at `expires_at`.
- **`FormattedText` draws the details** as React elements, never as HTML: headings,
  lists, bold and https links. The dashboard's preview has its own copy of these rules.

**Membership names** come from the cached group list, which is stale until
`reconcile_groups` has run. So `handle_membership_changed` owns the reconcile and
reads names on *both* sides of it, and the fresher answer wins. **Why:** a joiner
is not cached yet before the reconcile, and a group that was left or deleted is
gone after it.

**Popout behaviour** (`components/app/notifications/NotificationsPopout.tsx`):

- Anchored to the bell in `sidebar-bottom` and portalled to `document.body`. It
  grows upward, so its top is computed after measuring rather than passed in.
- Rows render 15 at a time behind a "Show more" button; the count resets when
  the filter changes or the popout reopens.
- Filter chips only appear once more than one category is present.
- A row's icon comes from its kind, then from the prefix of its id (`reminder:storage`,
  `group-comment:`, `security-code:`). An id prefix renamed in Rust falls back to the
  kind's own icon, so change `glyphFor` with it.
- Opening the popout, closing it or clicking a row marks nothing read. A row's **Mark read**
  button does, as does **Mark all read**. Closing a notice also marks it, or it would show
  again.
- The outside-click handler ignores `[data-notif-bell]`. Otherwise the bell would
  close the popout and then reopen it with its own click.
- A row carrying `group_id` in its `data` opens the Groups screen on click or
  Enter. Invites awaiting an answer are excluded, because answering must not be a
  side effect of trying to read the row. The row opens the Groups screen, not the
  group itself; per-group deep linking would need a selection prop on
  `GroupsScreen`.

**Sound and the OS toast** hang off `raise` instead of off each caller: they are
the same feed, heard rather than read. `raise_cued` captures title, body and cue
*before* the store takes ownership of the row. It then acts only if `upsert`
reported a real change. **Why:** `notifications_refresh` re-reads the server's
invites on every panel open, and a sound per re-read would be unbearable.

- **A `Cue` is a family, not an event.** Six cues (`copy`, `paste`, `arrived`,
  `knock`, `unlocked`, `refused`) cover every source above. Rising means something
  came, falling means something was refused, and lower and slower means a person
  rather than a thing. `Cue::for_kind` maps a `NotificationKind` to one cue.
  `raise_cued` lets a caller override it where the kind is too broad: a group
  becoming readable and a join being approved are both `group_activity`, and both
  want `unlocked`. **Why:** a small set is one the user can learn.
- **Rust decides when, the webview decides what it sounds like.**
  `notifications::cue` emits `ui:cue` with the name. `src/sounds.ts` synthesizes
  the tone in WebAudio and caches a buffer per cue. Nothing ships as an audio file,
  and no audio backend is linked into the binary. The main window is the only
  listener, so a cue plays once even though the popups are separate webviews. The
  main window also outlives every popup, since closing it either hides it or
  exits the app.
- **Copy and paste are cued at the two command call sites**
  (`clipboard::commands`), never inside `runtime::notifications::notify_if_enabled`.
  They are also the two cues that default to *off* (`sound_copy`, `sound_paste`).
  **Why:** the clipboard watcher calls that helper on every capture, so a cue
  there would fire on every copy anywhere in the OS.
- **The OS toast only fires while the app is not focused**
  (`runtime::os_notify`). The check asks whether the main window is both visible
  and focused, and an error from either question reads as "not focused".
  **Why:** a toast for something the user is looking at says the same thing twice.
  A toast nobody needed costs less than dropping the only sign that something
  happened.

Settings, all device-local: `sound` (master), `sound_copy`, `sound_paste`,
`os_notifications`. There is no volume control. The Settings screen previews the
four cues the user cannot fire on demand (`arrived`, `knock`, `unlocked`,
`refused`) through the frontend's `playCue(cue, true)`, which ignores the per-cue
settings. The frontend module holds the settings in memory. The Settings screen
calls `configureSounds` directly as well as writing them, so a change takes effect
on the next cue rather than the next launch.

**Why:** one level, chosen to sit under whatever else is playing, beats a slider
nobody moves twice. The preview ignores the per-cue settings because the user has
to hear a cue to decide whether to turn it on.

---

### 4.5.1 Reminders

A reminder is a link, a note and a time (`reminders/`). It lives on this device only and
never goes through sync. Times are the machine's own clock (`clock::local_ms`), not the
shared one: "tomorrow at 9" means 9 on the clock the user sees.

**The offer.** `links::offered` accepts a text copy that is nothing but one web address of a
site. `localhost`, names without a dot and addresses made of numbers are left out.
`link_to_offer` also refuses secrets, a link that already has a reminder waiting, and
everything while the setting `link_reminders` is off. Both capture paths ask it: the watcher,
which then leaves out the "Copied" toast, and the copy shortcut when the copy popup is off.
With that popup on, a copy by shortcut opens only the copy popup.

**Coming due.** `start_sweep` looks every 5 seconds. `ReminderStore::take_due` marks what it
returns with `fired_at`, so a reminder is told once, including one whose time passed while
the app was closed. A new time clears `fired_at` and `done_at`. Each one adds a `reminder`
row to the notification centre, without the note while encryption at rest is on, since that
table is not sealed. Finished ones are deleted 30 days later, at launch.

**The popup** (`link-popup`) shows one thing at a time, held in `LinkPopup`. An offer goes in
front of a due reminder, which comes back after it; a due reminder waits for an offer to
close, because the user may be typing a note into it. `present_link_popup` sizes and shows
the window without taking focus (`show_at_bottom_center`). An offer closes after 6 seconds, which a thin bar counts down, unless
the user points at it or uses it. A due reminder stays until it is answered or closed.

Linux has no popup that opens by itself (section 8.1), so there is no offer there, and a due
reminder is a desktop notification.

| Command | Purpose |
|---------|---------|
| `reminders_list` | Every reminder, soonest first |
| `reminder_create` / `reminder_update` | Add one; change its note, its time or both |
| `reminder_finish` / `reminder_delete` | Mark it done; remove it |
| `reminder_open` | Open the link in the browser; finishes a reminder that is due |
| `link_popup_content` / `present_link_popup` / `close_link_popup` | The popup window's own calls |

### 4.6 Cloud Sync Module

> **Status:** Implemented against the current Supabase-based backend contract,
> Rust module and React UI both.
> **Location:** `src-tauri/src/sync/` (UI in `src/components/app/account-screen/`
> and `groups-screen/`)
>
> **Auth path as built:** identity comes from **Supabase Auth**, not from a backend
> login route. `sync/supabase.rs` handles password login, signup, refresh and
> recovery; `sync/oauth.rs` adds PKCE for Google. The backend verifies the Supabase
> token and never issues one. The exact routes, headers, payloads and socket events
> are the wire contract: see
> `orange-copy-paste-clipboard-backend/docs/architecture.md`.

#### Google sign-in (two phases, and why)

The provider handshake does not use the `orange://` deep link. `sync/oauth.rs`:

- binds a loopback server on the first free port of `127.0.0.1:53170-53172`;
- uses that bare origin as the PKCE `redirect_to`, and opens the system browser;
- reads the `code` off the request line of the single request that comes back.

All three ports must be in the Supabase redirect allow-list.

Sign-in then stops before finalizing. **Why:** the session alone cannot decrypt
anything. The account password is the E2E secret, and only the user has it.

1. `begin_oauth` finishes the handshake and probes `bootstrap` to learn whether the
   account already has an envelope (`is_new`). It stashes the session in
   `pending_oauth`, returns `OAuthBegin` *and* emits `sync:oauth-ready`.
   `sync_oauth_pending` lets a freshly mounted UI pick the step back up. The event
   exists because the command's reply is lost if the window was hidden or reloaded
   during the browser hop.
2. `complete_oauth` takes the password, writes the envelope, and finalizes.

Three rules apply in phase 2. Each was once broken; see bugs #9 and #10 in
`docs/bugfix-history.md`.

- The stash is **cloned**, not taken, and cleared only on success. A wrong
  password must leave a retry possible; otherwise the only way to guess again is
  another trip through the browser.
- For a new account the **envelope is written before** the Supabase credential.
  The other order can leave an account that signs in and cannot decrypt.
- `focus_main_window` runs the moment the loopback capture returns, on both the
  success and failure paths. The browser owns the foreground through the whole
  handshake, and whatever happens next is in the app.

The loopback serves a result page built from the same `App.css` tokens as the
sign-in screen, linking `orange://` as a manual way back.

#### Deep links

One scheme, `orange`, declared under `plugins.deep-link.desktop.schemes` in
`tauri.conf.json`. A link arrives by one of two routes:

- the plugin callback in `setup`;
- the single-instance handler, for a URL opened while the app is already running,
  which arrives as argv rather than through the plugin. The handler also marks the
  launch as a trigger, so the running instance is not replaced.

`dispatch_deep_link` raises the window **first**, then parses. That order makes a
bare `orange://` a usable "come to the front" link, which the OAuth result page
uses. `parse_deep_link` then returns one of two shapes, keyed on the host:

| URL | Event | Consumed by |
| --- | --- | --- |
| `orange://join?code=<CODE>` | `groups:join-code` | `GroupsScreen`, which joins |
| `orange://reset?code=<CODE>` | `sync:password-reset` | `AccountScreen`, which sets the new password |

Any host other than `reset` that carries a code is a join, so
`orange://anything?code=` still works. **Why:** invite links already sent out rely
on it and cannot be re-sent.

`App` holds both events, not the screen that uses them. `App` stores the code and
switches screens; the screen reads it as a prop and calls back when it is done
with it. **Why:** neither screen is usually mounted when the link arrives.

#### Password reset, and change password

Both flows re-wrap the **same** UMK under the new password. **Why:** the password is
only a wrapping key (see `orange-copy-paste-clipboard-backend/docs/architecture.md`,
section 7.1), so a reset that minted a new UMK would leave everything already synced
unreadable.

The emailed link is PKCE, not the implicit flow:

- `recover()` sends `redirect_to = reset_page_url` plus an S256 challenge.
- The verifier goes into the **OS keychain**, install-scoped. A reset is requested
  while signed out, and an app restart usually separates the two halves.
- The link lands on a static page, which hands the code to `orange://reset?code=`.
- The code alone is useless: redeeming it needs the verifier, which never left the
  machine that asked.

`complete_password_reset` then recovers the UMK from the first source that has it:

| Source | Needs | When it applies |
| --- | --- | --- |
| In memory | already signed in | resetting from a running, signed-in app |
| Device wrap | this machine's keychain key | any machine that has signed in before |
| Recovery code | the code the user saved | the only source that works on a machine which has never signed in |
| Start over | nothing | last resort, and loses access to everything synced under the old key |

A supplied recovery code is tried first. If it fails, that failure is returned
rather than falling through, so a typo reads as a typo instead of "this device has
never held your key".

**Finishing a reset takes more than one attempt, by design.**

- The recovery field and the start-over button appear only once the plain attempt
  has failed and said why. The second attempt is the normal case, not the
  exception.
- The emailed code cannot be exchanged twice, so `SyncClient::pending_reset` holds
  the session from the first exchange for reuse.
- That session is dropped on success, and by `sync_cancel_password_reset` when the
  panel closes, because it is a live credential for the account.
- The device id is set on the reset's HTTP client before the wrap is fetched.
  Without it, the device-wrap source silently cannot apply (bug #15 in
  `docs/bugfix-history.md`).

#### Recovery code

A second account-wide envelope holding the same UMK, wrapped under a secret the
user keeps rather than one they remember.

- **Format.** 30 characters in six groups of five (150 bits), from a 32-symbol
  alphabet with `O`, `0`, `I` and `1` removed. Exactly 32 symbols, so each
  character is 5 unbiased bits from one random byte.
- **Wrapping.** The same Argon2id step and the account's own `kdf_salt` are
  reused; only the secret and the AAD differ (`umk-recovery-v1` against
  `umk-envelope-v2`, or `-v1` before the split). Sharing the salt is deliberate.
  The distinct AAD makes feeding one envelope to the other's unwrap fail loudly
  rather than half-work, and a test covers exactly that.
- **No credential half.** The code is never sent anywhere, so unlike the password
  it is not split into one.
- **Returned once, stored nowhere.** The code is generated in Rust and only its
  envelope goes to the server. The envelope is uploaded **before** the code is
  handed to the UI, so a code the user saves always opens something.
- **One live at a time.** Regenerating replaces the envelope, which is what
  revokes the previous code.
- **Forced at the next sign-in** when `bootstrap` reports
  `recovery_wrapped_umk: null`, which is true of every account predating this.
  The panel blocks **only the account screen**; clipboard, notes and capture keep
  working. Continue needs the "I saved my recovery code" box ticked. "Save as
  file" reuses `export_note_text`, which writes to Downloads. **Why:** a modal
  that stops the product is a worse failure than an unsaved code.
- **Starting over with a new key clears the envelope**
  (`DELETE /auth/umk/recovery`). Clearing it is also what makes the panel ask for
  a fresh code. **Why:** the envelope holds the key being abandoned. Left in
  place, it would hand a later recovery a key that decrypts nothing.

Two ordering rules, both learned in the OAuth flow:

- The **envelope goes up before the password changes**. The other order can leave
  an account whose password opens nothing.
- The reset **ends by signing in normally** with the new password, so device
  registration, key registration and the device wrap all run through the single
  path that owns them.

`change_password` is the same flow minus the code exchange, for a user who is
already signed in. Nothing has to be recovered, so nothing can be lost. The account
screen offers it, which is why the reset link is the fallback rather than the route.

**Requires a dashboard entry:** `reset_page_url` must be in Supabase
Authentication -> URL Configuration -> Redirect URLs, character for character.

- Without it, GoTrue ignores the redirect and falls back to the Site URL. That is
  how this used to mail a localhost link, and how it broke again when the backend
  changed hostname.
- An older release sends its own compiled-in value, and no later release can
  change that. Every value ever shipped has to stay listed until those installs
  have aged out.
- Releases up to 0.2.2 send `{server_url}/reset`, which the backend now answers
  with a 302 to the static page.

#### Overview

The sync module runs entirely in a dedicated background Tokio runtime, separate from Tauri's internal runtime, so it cannot block clipboard capture or the UI.

#### `mod.rs` - SyncClient

`SyncClient` is the public handle held in `AppState`. Its main entry points:

- `on_new_clipboard_entry(entry)` / `on_new_note(note)` - called after a new entry
  or note is stored
- `on_update_clipboard_entry(entry)` / `on_update_note(note)` - called from the
  pin, label and edit commands
- `delete_entries(entry_type, items)` - reached from the delete commands through
  `forward_deletes`; writes the deletions to the outbox before sending them (see
  Deletes under `outbox.rs`)
- `choose_shares(key, group_ids)` - the user picked an item's groups
- `on_manual_push_clipboard_entry(entry)` / `on_manual_push_note(note)` - "Upload to
  cloud" on a picked item, which goes out even in manual mode
- `flush_and_pull()` - flush the outbox, then pull the delta (`sync_now`)
- `restore_sweep()` / `restore_if_owed()` - walk the whole account for rows missing
  here (see Restore sweep below)
- `schedule_settings_sync()` - debounce one settings round (see Settings Sync below)
- `start_ws_listener()` / `stop_ws_listener()` - WebSocket lifecycle (private)

On startup, when sync is enabled and a Supabase session can be restored:

1. Restore the Supabase session. On first login, bootstrap the account (fetch
   `kdf_salt`, unwrap the UMK) and register the device (obtain `device_id`).
2. Open the WebSocket connection. Opening it schedules a settings round, which
   pulls before it pushes.
3. Flush the outbox, then pull the delta after `last_server_ts`, page by
   page (`flush_and_pull`), decrypting and merging remote entries into the local
   store.
4. Sweep the whole account if a restore is due (`restore_if_owed`).

Manual mode stops after recovering group keyrings: steps 3 and 4 wait for Sync now.

The routes, query parameters and headers for each step are the wire contract: see
`orange-copy-paste-clipboard-backend/docs/architecture.md`.

**`sync_restore_session` does not wait for the restore.**

- It answers whether a session is *coming back*, from local state only.
- It then hands the attempt to `SyncClient::spawn_session_restore`. The outcome
  arrives on `sync:session-restored` or `sync:restore-gave-up`.
- The command returns in milliseconds, and `RestoreOutcome.restoring` is true from
  the first instant rather than only after a transient failure.

**Why:** the UI has nothing else to go on. While it awaited this command, it drew a
sign-in form over a live session, and users signed in again (bug #17 in
`docs/bugfix-history.md`).

Three local questions decide the answer, none of them touching the network:

| Question | Source | Answer |
|---|---|---|
| Is a client already built for this launch? | `AppState.sync_client` | Yes -> use it, and do not re-read `settings.json`. |
| Did the user turn sync off? | `SyncConfig::enabled` **and** `enabled_known` | Off only counts when the file actually said so; a `settings.json` that would not open is not a sign-out. |
| Is there anything to restore? | `SyncClient::has_stored_session` | Keychain refresh token plus a user id from the sync state (`kv` in `app.db`) or the install session pointer. A store that will not answer counts as yes. |

#### Restore sweep - rows missing here

A delta pull asks only for rows newer than `last_server_ts`, and the id map records
what this device pushed or pulled, not what it still holds. A row that was on the server
before this device caught up, or that this device lost since, sits behind the cursor for
good. The restore sweep is the way back.

- **What it does** (`sweep_locked`, under `flush_lock`): walks the account from no
  cursor, page by page, and merges only rows with no local copy (`MergeSource::Sweep`).
  It never touches a local copy and never moves the cursor. It is the only merge that
  lifts the same-device skip, and only for rows missing here: a row this device wrote
  and then lost is exactly what it is for.
- **What it leaves out** (`sweep_admits`): keys due in the outbox or with a push in flight,
  taken once before the walk, and keys removed during this run (`removed_this_run`,
  recorded when the removal starts). Tombstones and `local_only` markers apply as in
  any merge. A restored row is never pushed back.

| Trigger | Path |
|---|---|
| Startup and sign-in | `trigger_initial_sync` -> `restore_if_owed`. `finalize_session` owes one sweep on every sign-in (`restore_owed` in the sync state). If that launch's flush fails, the next `flush_and_pull` that succeeds runs the check (`restore_check_missed`). In Manual mode the launch makes no flush, so the check waits for Sync now. |
| Sync now | `sync_now` -> `restore_if_owed`, in every mode |
| A group key arrives | The key path runs `restore_sweep`. In Manual mode it only sets `restore_owed`. |
| Restore from cloud (Account screen) | `sync_restore_from_cloud`: flushes the outbox, then sweeps whatever is owed |

`restore_if_owed` sweeps only when `restore_due`: a sweep is owed, or either count rose
past `restore_mark`, the counts the last sweep left:

- **missing** - rows in this device's record with no local copy, leaving out removed,
  queued and in-flight keys.
- **gap** - the account's own live rows (the `/sync/breakdown` total) minus those
  present here, where an own row whose download is running counts as present
  (`restore_gap`). Only the server can count a row this device never pulled. Unknown
  when the server cannot be asked, and then it never triggers.

A sweep that meets one of the account's own live rows already here, with no id_map row
and no removal recorded, writes the row (`adopt_own_row`). A wiped map is rebuilt this
way, so its entries are kept with Keep history off and the gap after the sweep is real.

A count that falls lowers the mark, so the next rise is measured from there. Two more
things owe a sweep: a row whose group key has not arrived (the pull moves past it all
the same), and a blob download that ends without landing (`BlobClaim`). A sweep clears
`restore_owed` before it walks, so an owe raised during the walk survives it, and a
failed page puts back what was owed.

The answer is `sync::types::RestoreOutcome { restored, downloading }`, where
`downloading` counts blob-backed rows still fetching. It is not the session restore's
`RestoreOutcome` above.

**Limit.** The first sweep after updating can bring back many older entries at once:
everything a restart dropped under the old Keep history default, and any item an older
build deleted while signed out, since those builds sent no tombstone and kept no marker
for it.

#### `client.rs` - HTTP Client

- Wraps `reqwest::Client` with the base URL, the `Authorization: Bearer` header
  (Supabase access token), and the `X-Device-Id` header on device-scoped calls.
- On a 401, the client refreshes the Supabase session once and retries the original
  request. A 401 whose detail is `device_revoked` ends the session instead.
- Requests time out after 10s (`REQUEST_TIMEOUT_SECS`); blob transfers use their own
  longer timeout.
- A timeout or connect failure is retried twice, after 3s and then 8s
  (`TRANSPORT_RETRY_DELAYS`).
- A 429, 502, 503 or 504 is retried up to 3 times (`SERVER_RETRY_ATTEMPTS`). Each
  wait is the server's `Retry-After`, capped at 30s, or else 1s, 2s, 4s.

#### `ws_listener.rs` - WebSocket Listener

Maintains a persistent `tokio-tungstenite` WebSocket connection to the backend's `/ws`
endpoint. The connection handshake is part of the wire contract. The socket is opened
through `tls.rs` with the same trust as the HTTP client (below), so a pinned certificate
holds for both.

On each received message, dispatches to:

| Event                              | Action                                                                                                                                                        |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `sync:entry`                       | Unwrap the CEK (`personal` under UMK, else a carried group id through that group's keyring) -> decrypt -> insert or update in history/notes -> emit `sync:history-merged` or `sync:notes-merged`. Personal entries are skipped in manual mode; group entries always apply, and may auto-copy. Deletes arrive as tombstones on this event. |
| `device:online` / `device:offline` | Update sync status indicator via Tauri event                                                                                                                  |
| `group:membership_changed`         | Refresh groups, emit `group:membership-changed`; an owner whose members lost their keys mints a new group key and redistributes                                |
| `sync:catch_up`                    | Flush and pull after a random wait of up to 2 s; nothing in manual mode |
| `config:changed`                   | Read the server's settings and the plan again after a random wait of up to 5 s (see `limits.rs` below) |
| `account:closed`                   | Stop syncing (see Suspended accounts below) |
| `group:rekey`                      | Reconcile: adopt the ring the server holds for us (checked against `key_fingerprint`), prepend a newly minted key if we own the group and one is owed, and wrap for any member who lacks one |
| `ping`                             | Respond with `pong`; this refreshes the device's presence TTL server-side                                                                                     |

The table lists the main events. The full dispatch, including `user:presence`,
`device:revoked`, `group:entry_removed`, `group:comment`, `group:history_opened`,
`group:join_requested`, `group:join_decided`, `invite:received`, `invite:updated` and
`announcement:new`, is the `match` in `ws_listener.rs`.

On a dropped connection the listener reconnects after about half a second, doubling the
wait up to 60s, each wait shortened at random by up to half (`Backoff`). The wait starts over
only after a connection that lasted 30s. **Why:** every device loses the same server at
the same moment, and a server that takes connections and drops them would be asked again
at once by all of them. Each new connection reads the server's settings, then flushes and
pulls (no flush or pull in manual mode).

A socket refused with 4401 gives no reason. The listener then makes one HTTP request, whose
answer says whether the token was stale, the device revoked or the account suspended.

#### `outbox.rs` - What Still Has to Reach the Server

The `sync_outbox` table in `app.db` holds one row per entry key, and only intent: this
item needs sending (`upsert`), or this item needs deleting (`delete`).

| Column | Meaning |
|---|---|
| `key` | `clipboard:{id}` or `note:{id}` |
| `action` | `upsert` or `delete`. The newest change decides |
| `created_at` | When the oldest change still waiting was made. The flush goes in this order |
| `touched_at` | When the newest change was made. The `updated_at` a push carries |
| `trace_id` | Names the newest change in the logs and on every device it reaches. A resend keeps it |
| `refused`, `refused_at` | The reason code and time, once the server will never take it |
| `dismissed` | The user cleared this refusal from the list |

**Content, groups and keys are read at send time** (`push_item`). **Why:** the queue used
to hold finished ciphertext, so a retry sent old content to an old list of groups.

**Sending.** `queue_push` writes the row, then `send` starts one task per key
(`send_entry`):

1. The task reads the row's version (`rev`) and pushes the item as it is now. It waits
   first if 6 images or files are already uploading, or if about 16 MB of items are
   ready to go.
2. The answer clears the row only if `rev` is unchanged. An item edited meanwhile has a
   newer one, so the same task sends it again.
3. When nothing is due, the task gives up its claim on the key with the outbox locked, so
   a change made right after starts a task of its own.

**Requests** (`courier.rs`). An item that comes alone is sent at once. Items that arrive while
requests are out collect, and the next request takes up to `push_batch` of them, under
7 MB. A 422 undoes a whole request on the server, so its items are then sent one at a
time and a bad one holds back only itself.

**Uploads** are not confirmed, because a push that names a file confirms it. When a server
answers `invalid_blob`, the app confirms that file and pushes again. If that works, it
confirms every upload for the rest of the session.

Nothing is marked in the table while a push runs. A process that dies mid-push sends the
row again. If that first push had landed, the server answers `stale_update`; with no
server id on record the item goes out once more with a new time, which returns the id.

| The push ends in | The row |
|---|---|
| Accepted, or a stale update | Goes |
| `newer_version` | Stays or goes, after a merge (see `conflict.rs` below) |
| Server unreachable, 5xx, 401, 403, signed out | Stays, for the next flush |
| A group it is shared in has no key here yet | Stays until the key arrives (see Groups below) |
| 400, 413, 422, a refusing conflict, or a local limit | Stays, refused |
| The item is not on this device any more | Goes |

A 401 or 403 is not a refusal: it says the session is wrong, not the payload.

**Refused rows** (`Refusal`) keep a stable code. They are not sent again on their own: only
**Try again** on the Account screen, "Upload to cloud", or a new change makes one due.
Size limits are checked before a send, so an oversized item never reaches the network.
The server's own text is never stored.

**Deletes are written ahead, and stay deleted.**

- `delete_entries` writes every deletion in one transaction before sending any, so a crash
  between the local removal and the send leaves it on disk. The local copy is gone by
  then, so this row is the only record of what the user asked for.
- The tombstone names the groups the item is shared in, read from the id map as it is
  sent. The id map row goes once it lands.
- Uploading an item again before its tombstone went out turns the row into an `upsert`.
  It stays out of its groups, because the removal took it out of them.
- With sync off, `forward_deletes` writes a `local_only` marker for each item this
  device knows is in the cloud (`IdMap::mark_removed_offline`), one write per call. No
  tombstone is sent: queued with no client, it would replay under whichever account
  signs in next. The item stays on the server and on other devices, and the marker keeps
  it off this one.
- A merged live row for a key with a deletion in the outbox is skipped, and a sweep
  re-checks `removed_this_run` before inserting.

**A different account signing in empties the outbox.** A row names an item on this device,
so left behind it would send one account's items to another.

**Upgrading.** Schema step 3 turns each `sync_queue` op into a row and drops that table.
The last op for an item decides. The ciphertext is discarded, since the item is still here
to read again.

#### `conflict.rs` - Two Devices Change One Item

`sync_entries.base` records each item as this device and the server last agreed on it: its
`server_ts`, its groups, its pin, and a keyed hash of its text, title, label and labels.
Hashes, because encryption at rest does not cover the sync tables. A push sends that
`server_ts` as `base_ts`.

When another device changed the item since, the server answers `newer_version` with its
copy. `merge_pulled` takes that copy the same way it takes one from a pull, and
`merge_change` puts the two changes together:

| Changed | Result |
|---|---|
| A pin, a title or a label on one side, or labels on either | The change stands |
| A label on both sides | This device's label |
| A note's text or title on both sides | Both are kept. The note takes the server's text, and this device's text becomes a new note, "(conflicting copy)", outside every group |
| Groups | Groups added on either side stay, and removals on either side hold (`fold_shares`) |
| A note edited here and deleted there | The note stays and is sent again |
| Anything else deleted there | It goes |

What is left of this device's change is pushed again, at most 3 times in a row. After
that it waits for the next flush. An edit made in manual mode is in no queue, and is
merged the same way without being sent. `sync:note-split` moves an open editor to the copy.

An item that has not synced since this record was added has no base. Its next push is
judged by its time, as before.

#### `trace.rs` - Following One Action

Each change gets a random id, stored in the outbox and sent with the push. The device logs
`captured`, `queued` and `sent` under the `trace` target. Every other device logs `applied`,
`skipped` or `rejected`, and queues a receipt for the server.

- A line holds ids, a code and a time. It has no field for content, a label, a file name or
  an error's text.
- Receipts go out every `receipt_seconds`, up to 200 at once, from a loop of their own. The
  queue holds 1000 and drops the oldest. A batch that fails is dropped.
- A copy held back in manual mode is logged as `captured` and never sent.
- Removals learned from a pull leave no receipt: the server's removal records carry no trace
  id.

Names come from `sync/catalogue.json`. A test compares it with the backend's file when both
repos are checked out.

#### `limits.rs` - Limits From the Server

After each connection, and on `config:changed`, the app reads `GET /account`, or the settings
in discovery when the server has no such route. The last answer is kept in the sync
state for a launch that starts offline.

| Setting | Default | Range the app accepts |
|---|---|---|
| `max_entry_bytes` | 512 KB | 64 KB to 2 MB |
| `max_blob_bytes` | 5 MB | 256 KB to 5 MB |
| `push_batch` | 50 | 1 to 200 |
| `receipt_seconds` | 2 | 1 to 60 |

**Why the range:** a faulty server can make the app send less, never read and encrypt
without end.

#### Suspended accounts

A 403 `account_suspended`, a refused token refresh for a banned user, or `account:closed`
stops the socket, sends and pulls (`SyncClient::suspend`). The session, the local items and
the outbox stay, and `SyncStatusInfo.suspended` tells the UI. The app asks again every 30
minutes, and when the user presses Refresh or Retry. Once the server answers, syncing goes on.

#### After a long absence

The server keeps its records of removals and deletions for a limited time. A device whose
cursor is more than 80 days old therefore reads the whole account from the start
(`full_pull_locked`) **before it sends anything**. So does one whose pull answers
`removals_incomplete`, for a device with a wrong clock. Then it drops what was synced and
did not come back:

- Items other people shared, but only for groups the account is still in.
- The user's own items: they were deleted on another device (`drop_deleted`). An item that
  never synced stays.
- A note whose text changed here since stays under a new id, and is sent if it was waiting.
  **Why:** the other devices know the old id as deleted, at a version this device never saw,
  and signed sharing would refuse the note.

Nothing is dropped unless every page arrived. The user's own items also stay when the server
returns nothing at all from this account, because then it has lost the account and this
device may hold the only copy. A device that has done this waits 80 days before the next one,
because a quiet account's cursor stays old.

**One flush at a time.** `flush_and_pull` is serialised on its own lock. Its
triggers are manual Sync now, login, a socket reconnect, the background tick and a
window refocus. **Why:** two runs at once start from the same cursor and walk the
same pages. They race each other writing `last_server_ts`, and re-download the same
blobs off a metered quota.

**Triggers that work from the tray.** Two of those triggers keep a device syncing
while it is minimized to the tray, where the window never refocuses:

- **Every WebSocket reconnect** runs a flush + delta pull in the listener, as well
  as its groups reconcile. The socket only carries what arrives after it comes
  up. The flush + pull recovers a push that waited during the gap, and an entry
  another device sent while this one was down.
- **The 5-minute background loop** runs in realtime mode. It is a single delta pull
  from `last_server_ts`. It returns nothing
  when the socket already kept up, but flushes an outbox that no socket event
  happened to trigger.
- **Manual mode** is the only one held back: it flushes solely on Sync now.

#### `pending_work.rs` - Work Under Way

The `sync_work` table in `app.db` names every entry key with a blob download that has
started and not finished. Uploads need no record: the outbox row stays until the server
answers.

- **Recorded** in `merge_pulled` before a blob download starts. Every change is written
  to the table at once, so it never names finished work or misses started work.
- **Cleared** when the task ends (`WorkGuard`), after the download lands and its id_map row
  is written. Two tasks for one key clear it only when both end.
- **Kept** when the process ends first. `SyncClient`'s `Drop` closes the store before the
  runtime drops its tasks, so their guards leave the records alone.
- **Re-driven** after each `flush_and_pull` that succeeds, so a delete another device
  made meanwhile has landed first. A download becomes a restore owed. An `upload` row left
  by an older build moves to the outbox if its entry is still here. In Manual mode that
  waits for Sync now.
- **Reset** with the id map when a different account signs in.

**A record that will not read.** The four sync tables share `app.db` with the stores.
A read that fails is logged and answers `None`, which
`SyncClient::keep_keys` and `keep_keys_in_db` turn into "keep everything" for that
exit. A database that will not open at all is replaced by an in-memory one for the
session (section 7.1), so every record starts empty, and the next launch on the real
file starts from what it held.

#### `signed_sync.rs` - Signed Sharing

Signed sharing is encryption format 3. Content is still AES-256-GCM with a random key per
item. What it adds is a signature on every item, share, removal and member list, so the app
checks who did something instead of believing the server. What changes from format 2 is in
the backend's `docs/architecture.md`, section 7.6. The bytes are in
`signed_objects/FORMAT.md`.

It runs only while the server's `v3_enabled` setting is on. Without it, `SyncClient::signed`
is `None` and everything syncs in format 2.

| Part | Job |
|---|---|
| `signed_objects/` | Builds and checks the signed bytes |
| `vault/` | Decides what to accept: identities, pins, member lists, versions. Never touches the network or the disk |
| `signed_sync.rs` | Sends the requests, and saves what the vault says in `sync_vault` |
| `account_move.rs` | Moves an account's old items |

**Order of saving.** An item is stored first and the vault's changes right after it, before
the cursor moves or the outbox row goes. A crash in between makes the same row come again.

**When syncing stops.** If the server returns another identity for this account, or security
data older than this device has seen, syncing halts with a message. Local items stay.

**Moving an account.** `move_account` starts after a pull and is repeated until nothing old is
left:

1. `Db::back_up` copies the database to `app-backup.db`.
2. The owner's app publishes a first member list for each group it owns. It takes the
   existing members from the server's list, because nothing better exists for them.
3. Each of the account's own old rows is opened from the server's copy, sealed as format 3
   and pushed. No progress is saved. The server is asked again which rows are old.
4. The app stores the account marker. From then on every device refuses this account's old
   rows, and the server refuses new ones.

An item in a group whose owner has not updated yet waits, and goes on syncing the old way.
Comments written before the move stay in format 2.

`app-backup.db` is deleted 14 days after the move, or at once when encryption at rest is
turned on. Until then it can hold items that were deleted since.

**Security codes.** The app remembers a person's identity the first time it sees it. It asks
again at the start and then once an hour. If the server names another one, that person gets no
keys, and `note_changed_codes` raises a `security-code:` notification once per new code.
`person_security` returns the 60 digits both people compare. `person_security_confirm` takes
the code that was on screen and refuses it if it has changed since.

#### `crypto.rs` - Encryption Primitives

The primitives of format 2, and the password, recovery and device envelopes, which format 3
keeps. Raw key material stays in this module, `signed_objects/` and `vault/`.

| Function                                                | Description                                             |
| ------------------------------------------------------- | ------------------------------------------------------- |
| `derive_master(password, email) -> [u8; 32]`             | One Argon2id pass over the password, salted with the normalized address; the exact parameters are the backend doc's (they must match cross-device or unwrap fails) |
| `derive_auth_key(master) -> String`                      | The HKDF half sent to Supabase as the account credential. The only password-derived value that leaves the device |
| `derive_kek(master, kdf_salt) -> [u8; 32]`               | The HKDF half that wraps the UMK; never leaves the device |
| `derive_legacy_kek(password, kdf_salt)` / `unwrap_umk_legacy` | Read-only path for an envelope written before the split (`umk-envelope-v1`), so `finalize_session` can re-wrap it |
| `wrap_umk(kek, umk) -> String` / `unwrap_umk(kek, b64)`  | Wrap/unwrap the random UMK envelope (`umk-envelope-v2`); unwrap fails => wrong password |
| `encrypt(key, plaintext, aad) -> String`                 | `base64(nonce \|\| AES-256-GCM(key, plaintext, aad))`   |
| `decrypt(key, ciphertext_b64, aad) -> String`            | Decode base64 -> split nonce -> AES-256-GCM decrypt       |
| `generate_device_keypair() -> (privkey, pubkey)`         | Generates device keypair; privkey stored in OS keychain |
| `x25519_shared_secret(privkey, peer_pubkey) -> [u8; 32]` | ECDH for device key handshake and group key wrapping     |
| `group_key_fingerprint(key) -> String`                   | Truncated hash the owner publishes so a member can tell a genuine keyring from one another member made up |
| `random_key() -> [u8; 32]`                               | Random key: the UMK, a group key, or a per-entry CEK     |
| `wrap_key(wrapping_key, key) -> String` / `unwrap_key(...)` | Wrap/unwrap a CEK or group key; failure means wrong key  |
| `pkce_pair() -> (verifier, challenge)`                   | S256 pair for an OAuth or password-reset hop             |
| `store_reset_verifier` / `load_reset_verifier` / `clear_reset_verifier` | The reset verifier in the OS keychain, install-scoped - the two halves of a reset are usually separated by a restart |
| `generate_recovery_code() -> Zeroizing<String>`          | 150 bits, six groups of five, look-alike characters removed |
| `normalize_recovery_code(input)`                        | Dashes and groups out, uppercased - whatever the user types back derives the same key |
| `wrap_umk_recovery` / `unwrap_umk_recovery`             | The recovery envelope: `Argon2id(code, kdf_salt)` with AAD `umk-recovery-v1` |

**Encryption invariant:** callers pass the UMK in at call time from the in-memory `SyncClient` state. It is never written to disk. `crypto.rs` receives it as a `&[u8; 32]` reference.

**AAD (additional authenticated data)** is the entry's `client_id`. It binds each ciphertext to its entry, which blocks moving a ciphertext onto another entry.

#### `commands.rs` - New Tauri Commands

| Command                | Signature                                           | Description                                                                              |
| ---------------------- | --------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `sync_login`           | `(email, password, device_name) -> Result<SyncUser>` | Sign in via **Supabase Auth**; `POST /auth/bootstrap` (derive UMK from `kdf_salt`); `POST /auth/devices` (register the device under the machine's own name, `device_name` only when the OS has none); cache the Supabase session. A silent restore registers again the same way, so a row's name and app version follow the machine |
| `sync_logout`          | `() -> ()`                                           | Remove this device from the account (5 s at most); sign out of Supabase; clear UMK                        |
| `sync_get_user`        | `() -> Option<SyncUser>`                             | Returns cached login info if authenticated                                               |
| `sync_get_status`      | `() -> SyncStatusInfo`                               | `{ connected, pending_count, skipped_count, skipped, last_synced_at, suspended, plan }`. `last_synced_at` moves when an item is sent or received, or a pull completes; a failed pull leaves it alone. `skipped` lists refused outbox rows, each with a stable `code` and the sentence for it |
| `sync_now`             | `() -> ()`                                           | Flush the outbox, pull the delta, then sweep if a restore is due                          |
| `sync_reconnect`       | `() -> ()`                                           | Restart the live socket now instead of waiting out the backoff; the result arrives as `sync:status-changed` |
| `sync_restore_from_cloud` | `() -> RestoreOutcome`                            | Flush the outbox, then sweep the whole account for rows missing here (Restore from cloud) |
| `sync_set_enabled`     | `(enabled: bool) -> ()`                              | Toggle sync; persists to `settings.json`                                                 |
| `sync_set_mode`        | `(mode: String) -> ()`                               | Cloud sync mode for this device, `realtime` or `manual`; persists to `settings.json`     |
| `sync_get_mode`        | `() -> String`                                       | Current cloud sync mode                                                                  |
| `sync_schedule_settings` | `() -> ()`                                         | Schedule a settings round after a user edit to a `ROAMING_STORAGE` key (see Settings Sync); nothing to do without a `SyncClient` |
| `sync_settings`        | `(json: String, round: u64) -> ()`                   | One settings round (see Settings Sync). React invokes it on `sync:collect-settings`; `json` is its `localStorage` part, `round` the number the event carried |
| `sync_settings_refused` | `(json: String) -> ()`                              | React refused values a newer build wrote; resets their base so the next round does not push over them |
| `sync_reset_password`  | `(email: String) -> Result<()>`                       | Mint a PKCE pair, keep the verifier in the keychain, ask Supabase to mail a link to `reset_page_url` |
| `sync_complete_password_reset` | `(code, new_password, recovery_code?, device_name, start_over) -> Result<SyncUser>` | Redeem the emailed code, recover the UMK, re-wrap it under the new password, then sign in. `start_over` mints a new key and gives up the old data |
| `sync_change_password` | `(new_password: String) -> Result<()>`                | Signed-in password change: re-wrap the in-memory UMK, then set the password. Cannot lose anything |
| `sync_create_recovery_code` | `() -> Result<String>`                           | Mint a code, wrap the UMK under it, store the envelope, return the code once. Also how regenerating works - storing revokes the previous code |
| `sync_has_recovery_code` | `() -> Result<Option<bool>>`                        | Whether the account has an envelope. `None` = not known (no session), which the UI must not read as "no" |

**More sync commands (summary).** Names and one-line purposes only; the full
signatures live in `sync/commands.rs`.

_Auth and session:_

| Command | Purpose |
| --- | --- |
| `sync_signup` | Supabase sign-up, then bootstrap + device registration |
| `sync_oauth_begin` | Phase 1 of Google sign-in: the browser handshake |
| `sync_oauth_complete` | Phase 2: finalize the stashed session with the account password |
| `sync_oauth_pending` | The OAuth attempt still waiting on a password |
| `sync_oauth_cancel` | Discard a stashed OAuth session |
| `sync_cancel_password_reset` | Drop the held reset session when the panel closes |
| `sync_restore_session` | Whether a session is coming back, from local state (see above) |

_Refused and unsynced items:_

| Command | Purpose |
| --- | --- |
| `sync_clear_skipped` | Dismiss the list of refused items. They keep their badge |
| `sync_retry_skipped` | Send every listed refused item again, and every refused deletion |
| `sync_preview_unsynced` | Measure a bulk upload (count, image bytes, free space) first |
| `sync_push_unsynced` | Push every local item the server has never seen |
| `sync_push_entries` | Push the named items, pushed before or not |
| `sync_unpush_entries` | Tombstone the named items server-side, keep local copies |
| `sync_unpush_all` | Tombstone everything this account holds on the server |

_Server and state queries:_

| Command | Purpose |
| --- | --- |
| `sync_server_entry_count` | How many rows this account still has server-side |
| `sync_server_breakdown` | Server rows split by clipboard/notes and by kind |
| `sync_bulk_progress` | Where a bulk upload or removal has got to |
| `sync_get_entry_owners` | Which account wrote each received entry |
| `sync_get_entry_arrivals` | When each received entry reached this device |
| `clock_offset_ms` | This machine's measured clock error against the server |
| `sync_get_deleted_markers` | Placeholders for items removed from a group |
| `sync_get_entry_states` | Per-entry sync state for the card badges (`useEntrySyncStates()`) |
| `sync_get_refusal_reasons` | Why each refused entry was refused, in the words the badge shows (`useRefusalHint()`) |
| `sync_catch_up` | Cheap refresh after the window returns to the foreground |
| `sync_get_connection` | Whether this build knows which deployment to talk to |

_Developer options (`developer.rs`, the tools under the Developer options switch at the end of Settings):_

| Command | Purpose |
| --- | --- |
| `dev_get_config` | The current backend profile, the compiled-in one, whether anyone is signed in, and the update-feed override |
| `dev_discover` | `GET {server_url}/.well-known/orange-copy-paste.json`: the server's Supabase URL, publishable key, reset page and versions |
| `dev_test_backend` | Try a profile without saving it: `/internal/healthz`, the `X-API-Version` header against the `v1` this client speaks, the discovery route, one WebSocket handshake, and `{supabase_url}/auth/v1/settings` with the key. Reports the certificate's SHA-256 and whether the public roots trust it |
| `dev_set_backend` | Save a profile. Refused while signed in (the session, device record and keys belong to the current server); drops the sync client so the next one reads the new settings |
| `dev_reset_backend` | Remove the overrides so the compiled-in deployment applies again. Same refusal; the button is its own row between Connection and Update feed, so it is visible while the editor is gated, disabled with a "Sign out first" tooltip (or "Already on the default server"), and asks for confirmation |
| `dev_set_update_override` | Set or clear `update_feed_url` and `update_pubkey` |
| `dev_connection_status` | Engine snapshot (WebSocket state and history, device id, cursor, queue, in-flight pushes, recorded transfers) plus one live health round trip with its RTT. Signed in to that server, the RTT is `SyncHttpClient::ping_ms` on sync's open connection, the account card's figure; signed out, the fresh probe's, handshake included. The health body's `db` and `redis` fields are the strings `ok`/`error` (the backend's `HealthResponse`); a bool is read too |
| `dev_ping_server` | `count` (1-10) health requests in a row under the same trust as sync, timed one by one (on sync's open connection when signed in to that server, else each on a new one); returns the successful round trips and the failure count. The icon button beside Reachable sends 5 and shows the average in place of the one-shot RTT until the next Refresh |

The endpoint values are public, so reading them out is fine; writing them is only ever
done by these commands. `set_setting` refuses every key `SyncConfig::is_endpoint_key`
names, so a script in the webview cannot repoint the app, loosen the transport rule or
change where updates come from.

_Devices and addressed invites:_

| Command | Purpose |
| --- | --- |
| `sync_get_quota` | Blob storage used and available |
| `sync_list_devices` | Devices registered to this account |
| `sync_revoke_device` | Deactivate another device (never this one) |
| `sync_list_invites` | Received and sent invites |
| `sync_send_invite` | Invite an existing account to a group by email |
| `sync_accept_invite` / `sync_decline_invite` | Answer a received invite |
| `sync_revoke_invite` | Withdraw an invite you sent |

**Group commands** (all sharing goes through these):

| Command                   | Signature                                                       | Description                                                                                                              |
| ------------------------- | --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `groups_list`             | `() -> Result<Vec<Group>>`                                        | Reconcile with the server: fetch groups, recover or mint keys, prune groups we were removed from. Does network + key work |
| `groups_cached`           | `() -> Vec<Group>`                                                | The cached list, no network. Until the server answers it is the list saved by the last run. What presence ticks and the share menu read                                                  |
| `group_create`            | `(name: String, share_history: Option<bool>) -> Result<Group>`     | Create a group, mint its first key, register the wrapped key for yourself                                                 |
| `group_join`              | `(invite_code: String) -> Result<()>`                             | Join by code (pasted links and casing are tolerated); the owner wraps a key for you on its next reconcile                 |
| `group_leave`             | `(group_id: String) -> Result<()>`                                | Leave; the server asks the owner's app for a new group key                                                                |
| `group_delete`            | `(group_id: String) -> Result<()>`                                | Owner only; deletes the group for everyone                                                                               |
| `group_remove_member`     | `(group_id: String, member_user_id: String) -> Result<()>`         | Owner only; removal triggers the rekey path                                                                              |
| `group_set_entry_shares`  | `(entry_id: String, entry_type: String, group_ids: Vec<String>) -> Result<()>` | The explicit share gesture: records a state per group, then pushes the entry with the CEK wrapped for exactly these groups |
| `sync_get_entry_shares`   | `() -> HashMap<String, Vec<String>>`                              | Group ids per item, shared or waiting for a key, keyed `"clipboard:{id}"` / `"note:{id}"` - feeds the card indicators and share checklists             |
| `sync_get_share_times` | `() -> HashMap<String, HashMap<String, u64>>` | When each item was shared into each group, same keys, then group id. Kept for items that were taken out. An item with no known time is absent |
| `sync_get_remote_entries` | `() -> Vec<String>`                                               | Same keys, for items another member wrote (their CEK unwrapped through a group keyring, never `"personal"`) - the direction glyph on group rows |
| `group_set_autocopy`      | `(group_id: String, enabled: bool) -> Result<()>`                 | Per-group, per-device: write incoming group entries to the clipboard                                                      |
| `group_set_send_filter`   | `(group_id: String, filter: SendFilter) -> Result<()>`            | What of yours flows into that group automatically; stored in the synced settings blob                                    |
| `group_get_send_filters`  | `() -> HashMap<String, SendFilter>`                               | All send filters, by group id                                                                                            |

**More group commands (summary):**

| Command | Purpose |
| --- | --- |
| `group_join_requests` | People waiting to be let into a group (for approvers) |
| `person_security` | The code to compare with a member, and whether it was compared |
| `person_security_confirm` | The user compared that code and it matched |
| `group_my_join_requests` | Groups this user asked to join and is waiting on |
| `group_approve_join` | Let somebody in; the group key rides with the approval |
| `group_decline_join` | Turn a join request down |
| `group_set_members_can_approve` | Owner: choose whether members may approve joins |
| `group_invite_link` | Build the shareable https link for an invite code |
| `group_remove_entry` | Take a shared entry down from a group (owner, or its author) |
| `group_set_share_history` | Owner: let members read what was shared before they joined |
| `group_set_appearance` | Owner: set the group's icon and color keys (empty goes back to the automatic pick); every member sees them |
| `group_comment_add` | Post a comment on a shared entry |
| `group_comments_list` | One entry's comment thread, oldest first |
| `group_comment_counts` | Comment tallies for a whole group's feed |
| `group_comment_delete` | Delete a comment (author or group owner) |
| `group_clear_removed` | Drop the removed-entry placeholders for one group |

#### File and Video Sync (5 MB Limit)

`kind: 'file'` entries captured from CF_HDROP sync like an image, with one blob per
entry. The difference: the blob is a **ZIP of everything the entry names**, so the
single `blob_key`/`blob_size` columns carry any number of files and folders. This
reuses the image blob path (`upload_files_blob` mirrors `upload_image_blob`); the
crypto, quota, retry and skip handling are identical.

**Push** (`push_item`, `upload_files_blob`):

1. Sum the entry's input bytes, **recursing into folders** (a folder path's own
   metadata length is not its contents). Over 5 MB -> refused, no upload.
2. `zip_paths_to_bytes` packs each newline-separated path into one in-memory ZIP,
   preserving top-level names (disambiguated `name (2)` on a basename clash) and any
   folder structure. Empty/unreadable entries are skipped.
3. Encrypt the archive with `encrypt_bytes` (same CEK as the entry's row), then
   `request-upload` -> pre-signed PUT -> `confirm-upload`. A second, exact size gate
   rejects ciphertext over 5 MB.
4. Inline `encrypted_content` is a tiny descriptor, `{"archive":"zip"}` (the ZIP is
   self-describing); `blob_key`/`blob_size` point at the object.

When the server cannot be reached, or nobody is signed in, the outbox row stays and the
card keeps the amber "waiting to upload" badge, as for an image. A refusal (over 5 MB, or
the account out of room) is recorded on the row.

**Receive** (`spawn_blob_files_merge`, mirroring `spawn_blob_image_merge`):

- When the entry is already here and every path it names exists, the row is newer
  metadata for it: the files stay, and nothing is downloaded.
- Otherwise download the blob, decrypt it, and `extract_zip_to_dir` into
  `{app_data}/received-files/{client_id}/`. The archive goes into
  `{client_id}.incoming` first and is renamed into place once whole, and the old tree
  goes only after that. A failed extract leaves the old tree as it was. `enclosed_name`
  blocks zip-slip.
- `entry.content` becomes the extracted top-level paths, so the entry copies and
  pastes as a normal file-drop on the receiving device.
- A file entry from before this was wired has no `blob_key`. Nothing is
  materialized, and it stays local-only on the sender.

The same flow applies to video files (CF_HDROP paths to `.mp4`, `.mov` and so on).
The 5 MB check is per clipboard entry (the recursive sum across that one clipboard
event), not per file.

#### Groups - Sync Module Integration

A **Group** is the only sharing primitive: persistent, live, with any number of members,
and a user can be in several at once. One entry can land in all of them, which is why each
entry has its own content key.

**Encryption envelope.** For every push the client mints a random 32-byte **CEK**,
encrypts content and metadata once under it (AAD = `client_id`), then wraps the CEK:

- once under the **UMK** - so your own devices can always read your own entry without
  holding any group key;
- once under `keyring[0]` of each target group.

To read a shared entry, the client unwraps the CEK with the first carried group id it
holds a key for. It tries that group's keyring in order: an AES-GCM authentication
failure means "try the next key", so no epoch tracking is needed. The exact on-wire
shape of the wrapped-key map and the routing array is the wire contract:
`orange-copy-paste-clipboard-backend/docs/architecture.md`.

**Where an entry goes** is a state per group, kept in the id map
(`sync_entries.shares`, for example `{"<group id>": "waiting"}`):

| State | Meaning | On a push |
|---|---|---|
| `shared` | Shared there | Sent there. With no key here yet, the whole push waits |
| `waiting` | Shared there, but the group's key has not arrived | That group is left out |
| `removed` | Taken out | Not sent there |
| none | Nobody decided | Not sent there |

Two things set a state:

1. **The user**, from the card menu or bulk bar (`choose_shares`). This always wins.
2. **Send filters** - every group whose
   `SendFilter { enabled, kinds, labels, content }` matches, each evaluated
   independently (`apply_send_rules`). They run once, when an item is created on this
   device, and only if it has no state yet. An edit, an upload of an older item or a
   change to a filter shares nothing. The default is `enabled: false`. Filters live in
   the encrypted settings blob, so they roam between devices and the server never sees
   them. A `labels` filter sees only the labels the item has when it is created.

A push that leaves out a group the server has the item in withdraws it from that group.
That is why a `shared` group with no key holds the push back (`plan_shares`): keys are in
memory only, so just after a launch no group has one. A group this account has left is the
exception; it is left out and its state dropped.

A list stored by an older build becomes `shared` when the server has the item and
`waiting` when it does not. An empty list could mean "un-shared" or "never decided", so it
becomes no state: nothing is newly shared.

No matches means personal-only: one wrap, no `group_ids`. Local labels do not imply
sharing; they are only filter inputs.

**Group keys.** Each group has a keyring (`Vec<[u8; 32]>`, newest first). The client
recovers it from the server-side wrapped keyring, which is X25519-wrapped to a member's
identity public key. New entries encrypt under `keyring[0]`.

**Who hands a key over: any member holding it.** `reconcile_groups` wraps the ring for every
member who lacks one, whichever member's app is running. Three pieces make it safe:

- `GroupOut.my_wrapped_by` says whose public key opens our wrap. Null means the owner, so
  rows written before this keep working.
- `groups.key_fingerprint` is written by the owner alone, when it mints. A recipient checks
  the newest key of a received ring against it (`crypto::group_key_fingerprint`) and refuses
  on mismatch, because a *correctly wrapped wrong key* unwraps fine and then decrypts
  nothing. A refusal emits `group:key-rejected` and is not retried - waiting cannot turn a
  wrong key into the right one; the owner removing whoever sent it rekeys the group.
- **Minting stays the owner's**, so exactly one account decides what the current key is. A
  member hands the current key over also while a new one is owed. The request names the
  key, and the server drops it if the owner has replaced that key meanwhile.

**Why:** handing over used to be the owner's job alone. A member who joined while the
owner's app was closed could neither read the group nor write to it until the owner's app
opened, and nobody could shorten that wait. Nothing is given up, because every member
already holds the key in memory and could pass it on by other means.

**A new member usually has the key before they ask.**

- `attach_invite_key` wraps the ring for the invitee's identity key when the invite is sent,
  and `PUT /invites/{id}/key` parks it on the invite. Accepting moves it onto the membership.
- The invite route refuses an address with no account, so the invitee's key is registered
  by then.
- Best-effort: the invite is valid without it, and the ordinary path still covers them.

**Rekey.** A member being removed (or leaving) sets `groups.rekey_requested_at`; the
owner's next reconcile prepends a fresh key and redistributes. The other members keep their
wraps of the current key until then, so a restart does not cost them the group.

- Older keys stay in the ring, so old entries stay readable.
- The *owner's* wrap is never dropped - see bug #13.
- Revocation is best-effort: the removed member keeps whatever it already pulled, and never
  receives the new key.

**Sharing into a group with no key waits, and is not refused.**

1. `group_set_entry_shares` records the group as `waiting`.
2. `plan_shares` leaves a waiting group out, so nothing unreadable is pushed.
3. When the key is first held in this run, `flush_pending_shares` queues every item waiting
   for that group. An accepted push turns `waiting` into `shared`.

The state is in the id map row, so the wait survives a restart. The UI shows it as a dimmed share chip and a "waiting" row in the
share menus.

**Four things reach the notification centre, not only a toast.** **Why:** a toast fired
while the window is hidden is a toast nobody saw, and all four happen when the user is
usually elsewhere.

| Raised by | Kind | Row |
|---|---|---|
| `note_group_readable` | `GroupActivity` | A group became readable, and how many held shares went out with the key. One row per group (`group-key:{id}`), so a later rekey cannot raise a second - a rekey is not the user gaining access. |
| `note_comment` | `GroupActivity` | Somebody commented on an entry *we wrote*, or named us. Keyed on the comment id so a reconnect replaying `group:comment` cannot report the same reply twice. |
| `note_join_requested` / `note_join_approved` | `GroupInvite` / `GroupActivity` | Somebody asked to join a group this user may approve, and the answer to this user's own ask. Both are the same problem as the rows above: they land while the window is hidden, and the approver is the only thing standing between the joiner and a group. |
| `note_group_key_rejected` | `SyncWarning` | A keyring failed the fingerprint check. A warning because the group stays unreadable and nothing the user does in the app changes that. |

`note_comment` is deliberately narrow and carries no comment text. It skips two other
members talking on a third person's item, since this user is not in that conversation. It
leaves the decrypted body out because the notification store outlives the entry it points
at.

**Auto-copy.** Per group and per device (`group_autocopy:{group_id}` in `settings.json`,
deliberately not synced). Only WebSocket-delivered group entries can trigger it, never
personal cloud-sync entries and never a pull page, so a backfill cannot flood the
clipboard. The write goes through the shared suppress-then-write helper, so the watcher
dedupe invariant holds and the active-clipboard id stays correct.

**Manual cloud sync.** `sync_mode` is device-local, `realtime` or `manual`.

- In `manual`, the WebSocket stays connected, so groups, presence, invites and rekeys
  stay live.
- Personal entries arriving over the socket are not applied, nothing is pulled on a
  timer, and captures queue instead of uploading. `Sync now` sends and fetches.
- A `passive` mode (live socket, personal entries applied by a 5-minute pull) existed
  until 2026-10-30; a stored `passive` value now reads as `realtime`.

**Why it is safe:** `last_server_ts` advances only in the pull path, never on a
socket-applied entry. Anything skipped live is guaranteed to arrive on the next pull.

#### Settings Sync - What Gets Synced

The account holds one settings blob, encrypted under the UMK. Each device merges it with
its own values key by key; no device's copy replaces the blob whole.

The rule: what describes the account's data roams; how a device behaves or looks stays
on that device.

**Roams:**
- From `localStorage` (`ROAMING_STORAGE` in `App.tsx`): `label_names`, `label_colors`, `label_icons`.
  Entries and notes carry their labels to every device, so the list and its colors
  have to match.
- From `settings.json` (`ROAMING_JSON_KEYS` in `sync/commands.rs`): `group_send_filters`,
  `secret_formats`. A send rule is about the group, not the device, so it applies to new
  copies on every signed-in device; the Groups screen says so under the switch. The server
  never sees the plaintext label names it references. The token formats roam so a
  secret is labelled the same on every device.

The send rules and the token formats have a cloud after their name on screen (`synced` on
their row), so a new roaming key shown as a row needs one too.

**Per device (never applied from the blob):**
- `NO_LONGER_ROAMING`: `keep_history`, `autosave`, `theme`, and since 2026-12-16
  `close_to_tray`, `start_minimized`, `notification`, `notif_copy`, `notif_paste`,
  `layout`, `sort`, `paste_slots`. Older builds roamed them, so the blob keeps the
  account's values for those builds to read, but this build never applies or changes
  them. A look or a window behavior belongs to the machine it was chosen on: roaming
  them had one device's choice land on every other. `FORMERLY_ROAMING_STORAGE` in
  `App.tsx` keeps the localStorage ones in the startup cleanup of bad roamed values.
- `sync_enabled`, `sync_server_url`, `sync_mode`, `os_notifications`, `group_autocopy:{group_id}` - each device decides independently
- Window geometry, autostart, and every other `settings.json` key not listed above

**One settings round** (`sync_settings`, one at a time on `settings_lock`):

1. `schedule_settings_sync` waits out the debounce (`SETTINGS_DEBOUNCE_SECS`, 2s after
   the latest call, so a burst of calls makes one round), then emits
   `sync:collect-settings` with the current round number. React answers with its
   `localStorage` part and that number. A round that waited on `settings_lock` behind
   another finds the number moved on: its snapshot predates what that round applied, so
   it asks for a fresh one and ends. Every round that gets past this check, and every
   `sync_settings_refused`, moves the number on.
2. Pull the blob. One this device cannot decrypt ends the round with no push: it may be
   the account's only copy.
3. Merge (`merge_settings`) the account's values, this device's, and `settings_base`,
   this device's roaming values as of its last round (in the sync state). A key
   changed here since the base keeps this device's value; every other key takes the
   account's. With no base (first round on this device or account), the account wins
   and local values only fill keys it lacks.
4. Apply what the account changed. `settings.json` keys are written and stored into
   their in-memory flags at once; the `localStorage` keys go to React as
   `sync:settings`. When a base exists, it takes the values that landed at once, before
   any push, so a round that ends before step 6 (the push failed, another push won, or
   the app closed mid-push) does not leave them reading as changes made here. The
   `localStorage` values always land; the `settings.json` ones only when the write did.
   A first round has no base to add them to.
5. Push only when the merge differs from the account's blob, stamped later than the
   pulled one. The push names the pulled blob's own `updated_at` (0 when there was none)
   as `base_updated_at`, so the server stores it only over the blob it was merged from
   (the rule: `orange-copy-paste-clipboard-backend/docs/architecture.md`, section 5.3).
   If the server reports that another push won, nothing was stored: the base does not
   move to the merge but keeps what step 4 gave it, and another round merges against the
   newer blob. Rounds repeat this way only while another device keeps storing a blob
   between this device's pull and push.
6. Move the base to the merged blob, unless the `settings.json` write failed.

**Empty values never roam.** `is_unset` reads `null`, `""`, `"[]"` and `"{}"` as no
value, so an older build's `""` layout or `"[]"` labels cannot wipe a choice. A label
list emptied here stays empty here: it is not pushed, and the account's list is not put
back while it still matches the base. React drops a layout, sort or theme value it does
not know (from a newer build) and reports it through `sync_settings_refused`, so the next
round does not read this device's value as a change and push it over.

**Triggers:** sign-in and session restore (`start_ws_listener`), every socket connect
(a change made on either side while it was down), the `settings:updated`
socket event (including the echo of this device's own push), `set_setting` for a
roaming key, a send-filter change, and a user edit to a `ROAMING_STORAGE` key, which
React reports right after the write through `scheduleSettingsSync` in `types.ts` (the
`sync_schedule_settings` command). That command is gated like `set_setting`: it schedules
whenever a `SyncClient` exists, in any sync mode, and a round while signed out ends
before its pull. Nothing else that writes those keys schedules: a value a round
applied, the load-time cleanup of values an older build roamed, and the startup label
recovery are not edits made here.

**Why:** a fresh install used to push its whole blob, defaults and blanks included,
minutes after sign-in, over the account's (bug #31 in `docs/bugfix-history.md`).

**Limit.** Two devices that change the same key in the same moment end on the value
stored last. Changes to different keys both survive, but only on a server that honors
`base_updated_at`. A server that predates it ignores the field (its request model does
not forbid unknown fields), so this build still syncs with one as last-write-wins: that
server keeps whichever push is stamped later, and a change another device makes in the
same moment can be lost.

#### `config.rs` - Sync Settings

Sync adds these keys to the existing `settings.json` store:

| Key               | Type   | Default                             | Description                                                                |
| ----------------- | ------ | ----------------------------------- | -------------------------------------------------------------------------- |
| `sync_enabled`      | bool   | false                               | Master toggle for all sync behavior                                        |
| `sync_server_url`   | string | `DEFAULT_SERVER_URL`                | Backend API base URL; set to override the compiled default (self-hosting)   |
| `supabase_url`      | string | `DEFAULT_SUPABASE_URL`              | Supabase project URL - used for auth (GoTrue)                              |
| `supabase_anon_key` | string | `DEFAULT_SUPABASE_ANON_KEY`         | Supabase anon (publishable) key - client-side auth only                    |
| `reset_page_url`    | string | `DEFAULT_RESET_PAGE_URL`            | Where a password-reset mail lands; must match a Supabase Redirect URLs entry exactly |
| `allow_private_http` | bool  | false                               | Accept plain `http://` endpoints on private-network hosts (see the transport rule below) |
| `server_cert_sha256` | string | absent                             | Hex SHA-256 of the sync server's certificate. A leaf with this digest is accepted without a public root; applies to `sync_server_url` only |
| `update_feed_url`   | string | absent                              | A custom update feed; replaces both the stable and the beta feed while set (section 4.8) |
| `update_pubkey`     | string | absent                              | Minisign public key for that feed's bundles; absent keeps the built-in key |
| `developer_mode`    | bool   | false                               | Whether the Developer section shows its tools under the switch. Turning it on asks first. A plain preference, unlike the keys above |
| `sync_mode`         | string | `"realtime"`                        | `realtime` or `manual` - how personal cloud-sync entries move on this device; an old `passive` value reads as `realtime` |
| `group_autocopy:{group_id}` | bool | false                       | Write entries arriving from that group to the clipboard, on this device only |
| `group_send_filters` | object | `{}`                              | Per-group `SendFilter`; synced, unlike the two keys above                   |
| `secret_formats`     | object | absent (built-ins only)           | `{ off, custom: [{prefix, name}], disabled: [prefix] }`, the token formats secrets are labelled by (section 4.3, `secret.rs`); synced |

The four `DEFAULT_*` values are compiled in from `src-tauri/src/sync/config.rs`, the single
source for which deployment a build ships against. A key present and non-empty in
`settings.json` wins over its constant; an absent or empty key falls back to it.

**The transport rule** (`is_trusted_endpoint`). An endpoint override is taken only when it is
`https://` anywhere, `http://` to the local machine (`localhost`, `127.0.0.1`, `[::1]`), or,
with `allow_private_http` on, `http://` to a private-network host: RFC 1918, link-local,
CGNAT `100.64/10` (Tailscale), IPv6 unique-local and link-local, `localhost`, a single-label
name, or a name under `.local`, `.lan`, `.home`, `.internal` or `.home.arpa`. Anything else is
logged and the compiled-in value is used instead. The Developer commands apply the same rule
before writing, so a rejected URL never reaches the file.

**Key exchange** (`tls.rs`). Every TLS connection offers X25519MLKEM768 first, and still offers plain X25519 and TLS 1.2 to older servers. `install_default_provider` sets this for the whole process as the app starts.

**Certificate pinning** (`tls.rs`). With `server_cert_sha256` set, the HTTP client and the
WebSocket for `sync_server_url` are built on one `rustls` config whose verifier accepts a
leaf certificate with that SHA-256 as it is, and otherwise defers to the WebPKI roots. The
pin never applies to Supabase or blob storage. A connection test uses an observing variant
of the same verifier, which is how the Developer page can show the fingerprint it saw
and whether the roots would have trusted it, without ever accepting a certificate the
real client would refuse.

### 4.7 Runtime Module

#### `clipboard_watcher.rs` - Background Polling Thread

- Dedicated thread with **220ms polling interval**.
- **Windows and macOS**: a change token the OS bumps on every write (`GetClipboardSequenceNumber()`, `NSPasteboard.changeCount`). An unchanged clipboard costs one call per cycle and no read, and the token only advances once a capture succeeded, so a locked clipboard is retried.
- **Linux/X11**: a count of the GTK clipboard's `owner-change` signals (`platform/linux.rs`), which GDK gets from XFixes for every write by any app. It is `None` until the first signal arrives, so a session that never delivers it keeps reading every cycle rather than never reading again. After an image capture the watcher calls `malloc_trim` so the decode and re-encode buffers go back to the OS.
- **Linux/Wayland** (only when GDK runs natively, see the Linux note in section 4.7): no change token. A client only hears about the clipboard while one of its surfaces has focus, so the watcher reads every cycle and relies on the top-of-history dedupe.
- On change, calls `capture_clipboard_change()`:
  - Checks suppress flag (skips if set by user action).
  - Reads clipboard via `read_clipboard_capture()`.
  - Deduplicates against top history entry.
  - Shows the copy notification if enabled, before anything touches the disk: a push
    commits the row, the "Saved" label and the sync queue, each with an fsync, and a
    popup placed after them lagged the copy by that much (bug #36). The history lock is
    not held across it.
  - Takes it into history through `capture` (the dedupe above and the capture are two
    lock holds, so the capture checks again). On `Added` it emits `clipboard:new-entry`
    and pushes the entry to sync; on `Moved` it emits `clipboard:entry-moved` and sends
    the new timestamp as an update to the same id, so other devices reorder too.
  - On `Added` or `Moved`, updates `active_clipboard_ids` and emits `clipboard:active-ids`.
- Advances the sequence token only when capture succeeds. If the clipboard was locked, the next poll retries.

#### `hotkeys.rs` - Global Shortcut Handlers

Both popup shortcuts are the user's to set, per device, in Settings under Popups. The
state lives in `HotkeyState` (managed by `register_global_shortcuts` at startup):

| `settings.json` key | Meaning | Default |
| --- | --- | --- |
| `copy_shortcut` | Copy shortcut, a `global_hotkey` accelerator string | absent = primary+Shift+C |
| `paste_shortcut` | Paste shortcut | absent = primary+Shift+V |
| `copy_popup` | Show the copy popup after a capture. Off: the shortcut still captures, silently | `true` |
| `paste_popup` | Paste popup on. Off: its shortcut is unregistered and `--trigger paste` does nothing | `true` |

None of them roam. Primary is Cmd on macOS, Ctrl elsewhere. A saved shortcut that fails
to parse, validate or register at startup falls back to the default for that launch.

| Command | Purpose |
| --- | --- |
| `hotkeys_get` | Current `HotkeysConfig` (per popup: `enabled`, display `keys`, `isDefault`) |
| `hotkeys_set_shortcut` | Set a popup's shortcut, or reset it with `null`. Refuses a combo with no Ctrl/Alt/Cmd(Win), primary+C/V/X, or the other popup's combo; keeps the old one if registration fails |
| `hotkeys_set_popup_enabled` | Turn a popup on or off; for paste, (un)registers the shortcut |
| `hotkeys_pause` | Release both shortcuts while the Settings recorder listens, since the OS takes a registered combo before the webview sees it |

Each change emits `hotkeys:changed`. The on/off flags are atomics outside the bindings
lock: registering waits on the main thread, where the shortcut handlers run, so a
handler must never take that lock.

On Windows, `simulate_copy`/`simulate_paste` also release Alt and the Windows keys when
they are physically down, so a custom combo that holds them does not turn the sent
Ctrl+C into Ctrl+Alt+C.

**Copy shortcut** (`handle_copy_shortcut`):

1. Toggle-hide copy popup if already visible.
2. Set suppress flag (prevents watcher race).
3. Simulate Ctrl+C (with 120ms delays before/after).
4. Read the clipboard.
5. Take it into history through `capture`, as the watcher does.
6. Update `active_clipboard_ids`, emit `clipboard:active-ids`.
7. Only if step 5 added or moved an entry: emit `clipboard:new-entry` or `clipboard:entry-moved`, and show the copy popup with the entry preview unless `copy_popup` is off.

**Paste shortcut** (`handle_paste_shortcut`):

1. Toggle-hide paste popup if already visible.
2. Lock history, grab top 200 recent (`PASTE_HISTORY_CAP`) + all pinned (bounded by `MAX_PINNED`).
3. Emit `paste-popup:entries` to paste popup, show it near cursor.

#### `popup_windows.rs` - Multi-Window Management

Creates popup windows at startup (hidden, off-screen, frameless, transparent, always-on-top, skip-taskbar):

- **copy-popup** (388 wide, as tall as what it shows) - Copy confirmation with preview.
- **paste-popup** (sized by `paste_popup_size` in `popup_state.rs` for its layout and number of entries) - Quick paste list with keyboard shortcuts.
- **notification** (320x104) - Brief "Copied"/"Pasted" toast at bottom-right of screen.
- **link-popup** (392 wide, height follows its content) - Offers a reminder for a copied link and shows due ones, at the bottom center of the screen (section 4.5.1). Not on Linux.

**Hiding**: `hide_popup()` moves the window to `(-9999, -9999)` **before** calling `hide()`. **Why:** an invisible window left in place would intercept mouse clicks on the content underneath.

The module also sets up a handler that hides the copy and paste popups when the main window gains focus.

#### `notifications.rs` - Copy/Paste Notifications

Manages the "notification" popup window that appears briefly at the bottom-right of the screen. Linux has no such window: the copy and paste confirmations are off there, and the two toasts that ignore the preferences (a capture too large for history, and the wait for sync before a quit) go out as desktop notifications through the notification plugin.

- `show_notification(app, entry, action)` - Positions the notification window and emits a `notification:show` event with a `NotificationPayload { kind, action }`.
- `notify_if_enabled(app, entry)` - Shows a "Copied" notification if both the master toggle (`notification_enabled`) and per-type flag (`notif_copy`) are enabled.
- `notify_paste_if_enabled(app, entry)` - Shows a "Pasted" notification if both `notification_enabled` and `notif_paste` are enabled.

The frontend `Notification.tsx` component renders a dynamic label and icon (clipboard icon for "Copied", paste icon for "Pasted") based on the `action` field.

#### `platform/` - OS Abstraction

`platform/mod.rs` selects the correct submodule at compile time via `#[cfg]` gates and re-exports a uniform API. It also contains the cross-platform `popup_position()` and `notification_position()`, and `position_at(x, y)`, which turns a pair from this module into the `tauri::Position` the platform needs: physical pixels on Windows and Linux, logical points on macOS. Callers never pick the unit themselves.

| Function                       | Windows (`platform/windows.rs`)                                  | macOS (`platform/macos.rs`)                                  | Linux (`platform/linux.rs`)                                  |
| ------------------------------ | ---------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------ |
| `simulate_copy()`              | Releases Shift/Ctrl, sends Ctrl down, C down, C up, Ctrl up via `keybd_event`   | `CGEvent` key down/up for keycode 8 with the Command flag, posted to the HID tap; skipped and logged without the Accessibility permission | `xdotool key --clearmodifiers ctrl+c` (X11) or `wtype -M ctrl -P c -p c -m ctrl` (Wayland); `ydotool` if that fails |
| `simulate_paste()`             | Releases Shift/Ctrl, sends Ctrl down, V down, V up, Ctrl up via `keybd_event`   | Same, keycode 9                                               | `xdotool key --clearmodifiers ctrl+v` (X11) or `wtype -M ctrl -P v -p v -m ctrl` (Wayland); `ydotool` if that fails |
| `popup_position(w, h)`         | _(cross-platform in mod.rs)_ - near cursor, clamped to work area | _(same)_                                                     | _(same)_                                                     |
| `cursor_pos()`                 | `GetCursorPos()` -> physical pixel coordinates                    | `CGEvent::location()` -> points, top-left origin             | `AppHandle::cursor_position()` (GDK pointer, physical pixels); `xdotool getmouselocation` before setup; `(0, 0)` on Wayland |
| `work_area_for_point(x, y)`    | `MonitorFromPoint` + `GetMonitorInfoW`                           | `NSScreen.visibleFrame` of the screen under the point (menu bar and Dock excluded), flipped to top-left; `CGDisplayBounds` of the main display as the fallback | `Monitor::work_area()` of the monitor whose bounds contain the point (GDK `workarea`: geometry minus panels and docks), else the primary monitor; 1920x1080 before setup |
| `scale_factor_for_point(x, y)` | `GetDpiForMonitor` -> DPI scaling factor                          | Returns `1.0` (positions are already logical)                | `Monitor::scale_factor()` of that monitor (`GDK_SCALE`); `1.0` before setup |

**Note on simulate_paste (Windows)**: Before sending Ctrl+V, the function releases Shift and Ctrl, plus Alt and the Windows keys if they are down. **Why:** if the user still held Shift from the shortcut, the OS would otherwise see Ctrl+Shift+V instead of Ctrl+V. The macOS event carries its own modifier flags, so no release is needed there.

**Note on Linux, memory**: `main.rs` sets `WEBKIT_USE_SINGLE_WEB_PROCESS=1` before tauri starts, so WebKitGTK runs the four long-lived webviews (main, copy popup, paste popup, notification) in one web process instead of one each. Measure with proportional set size (`smem`, or GNOME System Monitor's own figure): a plain sum of resident sizes over the app, the web process and the network process double-counts the shared libraries. On Windows the WebView2 processes are the same cost listed under their own name.

**Note on Linux, display server**: GDK picks its own backend, native Wayland on a Wayland desktop. The app does not steer it, and it draws nothing that needs a client to place a window or keep one above the others: there is no splash and no notification window on Linux (section 8.1). A user who sets `GDK_BACKEND=x11` gets XWayland, and the code follows. `is_wayland()` reports what GDK connected to, recorded by `linux::init()` from the default display's backend and logged as `linux: session=... gdk=...`; before `init` it falls back to the session (`WAYLAND_DISPLAY` set and non-empty, or `XDG_SESSION_TYPE=wayland`). On Wayland the app tries `wtype`, then `ydotool`; on X11 it tries `xdotool`, then `ydotool`. The cursor and monitor queries go through the app handle that `linux::init()` stores at setup; `cursor_pos()` runs the GDK read on the main thread and gives up after 500 ms rather than block the clipboard watcher. Wayland also hides the cursor from clients and ignores a client's own window position, so `cursor_available()` is false there and popups center on the active monitor; global hotkeys do not reach the app on native Wayland, which is what the `--trigger copy|paste` CLI launch (routed to the running instance by the single-instance plugin) is for.

**Notes on macOS** (`platform/macos.rs`):

- **Accessibility.** Posting a keystroke into another app needs the app listed under Privacy & Security > Accessibility. `request_input_permission()` asks once, from `setup` (the system prompt appears at first launch); `simulate_*` re-checks `AXIsProcessTrusted` each time and no-ops with a log line when refused. Capture, popups and the clipboard write do not depend on it.
- **Screens are cached.** `NSScreen` is main-thread-only and the callers are not (the watcher thread, a paste command's thread). `prime_screens()` fills a table from the main thread at setup and whenever a caller happens to be on it (the hotkey handlers); off-thread callers read the table. A display change is picked up on the next main-thread call.
- **Focus goes back through `NSApp hide:`.** macOS leaves an app active after its last window hides, so a Cmd+V posted after the paste popup closes would land in this app. `hide_popup` calls `macos::deactivate` (tauri's `AppHandle::hide`) once no interactive window of ours is visible, which returns focus to the previous app. A hidden app's windows do not appear, so `show_toast` calls `macos::unhide_quietly` (`NSApplication::unhideWithoutActivation`) first; with the main window open nothing is hidden and focus stays there, as on Windows.
- **Accessory activation policy.** `lib.rs` sets `ActivationPolicy::Accessory` in `setup`: no Dock icon, no Cmd+Tab entry, the window is reached from the menu-bar icon. This is the tray-app behavior Windows has. `skip_taskbar` is a no-op on macOS.
- **Default global hotkeys are Cmd+Shift+C / Cmd+Shift+V** (`primary_modifier()` in `hotkeys.rs`). Rust builds the key labels (`Cmd`, `Option`), and the screens read them through `useHotkeys`.
- **Machine id** for the device fingerprint is the `IOPlatformUUID` from `ioreg`; **Open folder** uses `open`, **reveal** uses `open -R`.

#### `tray.rs` - System Tray

Sets up a system tray icon with a context menu:

- **Show Orange Copy Paste** - Shows/unminimizes the main window.
- **Quit** - Exits the app.

Left-clicking the tray icon also shows the main window. With the `close_to_tray` setting on, closing the main window hides it to the tray instead of quitting.

#### `window_state.rs` - Saved Window Geometry

Tracks every move and resize, and saves position, size and maximized state to `{app_data}/window-state.json` shortly after. Restores on startup with guards: minimum 200x200 dimensions, and a re-center if the position is off-screen.

#### `commands.rs` - Window-Control & Lifecycle Commands

Handlers for the popup and splash windows plus a few app-level toggles. The
frontend drives popup sizing and reveal through these.

| Command | Purpose |
| --- | --- |
| `present_copy_popup` | Reveal the copy popup at a measured height (one IPC hop) |
| `close_copy_popup` | Hide the copy popup |
| `close_paste_popup` | Hide the paste popup |
| `resize_copy_popup` | Resize the copy popup, re-clamped to its monitor |
| `resize_paste_popup` | Size the paste popup for a layout, a number of entries and an open or closed preview, re-clamped to its monitor |
| `close_notification` | Hide the copy/paste notification toast |
| `close_splash` | Close the startup splash from its own webview |
| `splash_set_updating` | Splash reports it is mid auto-update (holds the close timer) |
| `ui_screen_changed` | Frontend reports the active screen |
| `ui_group_changed` | Frontend reports the selected group |
| `open_data_folder` | Open the app-data folder in the OS file manager |
| `open_log_folder` | Open the log folder in the OS file manager |
| `folders_get` | Both folders, and whether each is the standard one (`folders.rs`, section 7.3) |
| `folders_choose_data` | Show the system's folder picker, or take the standard folder with `standard`, and check the choice. Returns the folder, its size to copy and whether it holds data already; `null` when the picker was closed |
| `folders_move_data` | Copy the large folders, write the move down and restart. `folders:copied` (`{ done, total }` bytes) reports on the copy. Returns `false` when it was stopped |
| `folders_stop_move` | Stop that copy and delete what it made |
| `folders_set_logs` | Pick a log folder, or take the standard one, and move the log there at once |
| `storage_set_encrypt_at_rest` | Turn encryption at rest on or off, rewriting every entry and note (section 7.1) |
| `storage_encryption_active` | Whether rows written now are sealed; false with the setting on only when the key could not be read |
| `log_from_webview` | One line from a window into the app log, under `webview:<label>` |
| `get_autostart` | Whether run-on-startup is enabled |
| `set_autostart` | Toggle run-on-startup (refused in debug builds) |

### 4.8 Health & Self-Update

`health.rs` runs the panic hook, the liveness watchdog, the write-failure notice and
the atomic replace the remaining files use (see section 4.1, Shutdown and the rotation
window). `logging.rs` is where everything they report ends up.

**The app log.** Every `log` record in the process goes to `app.log` in the log folder,
one line per record: UTC time to the millisecond, level, target, message. `init()`
installs the logger first thing in `run()`; `attach_file` opens the file at the top of
`setup`, once the app data directory is known, and a debug build prints every line to
stderr as well. At 5 MB the file rotates to `app.log.1`, that to `app.log.2`, and the
oldest goes. Records from crates this build does not own pass only at `warn` and above.
A window's `console.error` and `console.warn`, its uncaught errors and its unhandled
rejections reach the same file through `log_from_webview` (`src/log.ts`, installed with
the webview guards), under the target `webview:<window label>`. `health::note` is the
one wrapper: a fault raised anywhere lands at `error` under `health`, with its detail on
the lines below. The file write takes its lock with `try_lock`, so a panic raised while
the lock was held cannot hang the hook that reports it.

**A failure to start.** Tauri builds the `tauri.conf.json` windows, and WebView2 with
them, before `setup` runs, so a failure there comes before the log has a file and
before the panic hook below. It ends in tauri's own `Failed to setup app` panic, which
prints only to stderr, and a release build has none. `health::install_startup_report` covers that
gap: installed in `run()` before the builder, it acts only on a main-thread panic
before `health::startup_done` (the last line of `setup`). It opens the log itself,
in the folder `folders.rs` names, writes
`startup failed` with the message and location under `health`, and on Windows shows a
dialog with the error, the WebView2 download link and the log's path. Every other panic
passes through it.

Dialogs shown before any window exists go through `platform::dialog` (Windows): a task
dialog, so a link in its text (`<a href="https://...">`) is clickable and opens in the
browser. Task dialogs need common controls v6, which the manifest tauri-build embeds
asks for; `TaskDialogIndirect` is looked up at run time, and where it is missing (a
binary without that manifest, such as the test runner) a plain message box shows the
same text with the tags taken out, which is why each link shows its own address.

**WebView2 missing (Windows).** Every window is a WebView2 webview, so `run()` calls
`runtime::webview_runtime::ensure` right after the startup report goes in, before the
builder. It asks WebView2 for its version (`GetAvailableCoreWebView2BrowserVersionString`).
If there is none, the app opens the log early and asks, in a dialog, whether to
install the runtime; the dialog also links Microsoft's WebView2 page. On yes it downloads Microsoft's Evergreen bootstrapper (the link
tauri's NSIS installer uses, capped at 20 MB), checks it with `WinVerifyTrust` and
requires the signing certificate's organization to be `Microsoft Corporation`, runs it
with `/install` (Microsoft's progress window shows), deletes it and checks the version
again. Startup then carries on as normal. On no, or any failure (no internet, say), a
second dialog names the failed step and links Microsoft's WebView2 page, with Yes to
open it, and the process exits with code 1.

The installer runs the same check. Tauri's own WebView2 step is off
(`webviewInstallMode: skip` in `tauri.conf.json`): it installs without asking, and the
NSIS download plugin it uses speaks plain sockets only, so it cannot fetch the https
bootstrapper link. Instead `src-tauri/windows/installer-hooks.nsh` runs the installed
app with `--ensure-webview2` after the files are copied (`ENSURE_FLAG`), which runs only
`ensure` and exits 0 or 1; setup finishes either way. The hook skips updates and silent
installs, and the app asks again at its first launch. The app's own setup window installs
silently, so it runs `ensure` itself when the files are in place (section 7.4).

- **A panic latches the process as degraded** (`mark_degraded`, one-way). The UI shows
  a banner with a restart. User data keeps being written: every write is one row or a
  few, so a value a panic left half-updated can reach its own row at worst, never the
  whole store, and refusing the writes would lose everything captured after the fault
  for the sake of that row.
- **A deadlock latches nothing**, so a probe thread in `lib.rs` takes and releases
  every store lock every 2s and calls `beat()`. The watchdog raises `health:trouble`
  (`kind: stalled`) when the beats stop for 15s, and clears it when they resume.
- **A write that keeps failing** raises the same event (`kind: unwritable`) once it has
  lasted past a 6s grace period, from a file write or a database write alike
  (`note_store_write_failed`). One write that lands clears it.

These commands are polled at startup because the matching events only reach listeners
attached when they fired.

| Command | Purpose |
| --- | --- |
| `health_degraded_reason` | Why the process is degraded, or `None` while healthy |
| `health_trouble` | Why saving is not working, or `None` while it is |
| `health_restart_app` | Restart the app to rebuild in-memory state from the database |

`updater.rs` is the signed self-update flow. Updates are off in `tauri dev` by
design, so this path is only exercised from published builds.

The feed is the stable endpoint in `tauri.conf.json`, or `beta.json` on the beta channel.
A custom feed from Developer options (`update_feed_url`, section 4.6 `config.rs`) replaces
both while set, with `update_pubkey` as the signing key when the feed is a fork's rather
than a mirror's. The signature check itself is never skipped.

| Command | Purpose |
| --- | --- |
| `updater_check` | Ask the feed for a newer version |
| `updater_pending` | Whatever the last check found, for a late-mounting window |
| `updater_current_version` | The running version, for display |
| `updater_download` | Download and signature-verify the pending bundle (emits `updater:progress`) |
| `updater_skip_version` | Stop offering a version until a newer one appears |
| `updater_install` | Install the downloaded bundle; ends the process |

### 4.9 Events Emitted to the Frontend

Rust pushes state changes to the webviews as namespaced `domain:event` Tauri
events (kebab-case), distinct from the backend WebSocket messages the sync listener
consumes (those are in section 4.6, `ws_listener.rs`). Several sync events below are
the Tauri-side re-emit of a socket message the listener received. This table
summarizes the emitted events; the code is authoritative.

| Event | Emitted from | Meaning |
| --- | --- | --- |
| `clipboard:new-entry` | `runtime/clipboard_watcher.rs` | A capture was added |
| `clipboard:entry-moved` | `runtime/clipboard_watcher.rs` | A repeat copy moved an existing entry to the top (same id, new timestamp) |
| `clipboard:entry-deleted` | `clipboard/commands.rs` | An entry (or bulk selection) was removed |
| `clipboard:entry-pinned` | `clipboard/commands.rs` | An entry's pinned flag changed |
| `clipboard:entry-labels-changed` | `clipboard/commands.rs` | An entry's labels changed |
| `clipboard:entry-updated` | `clipboard/commands.rs` | An entry became a secret or stopped being one (payload: the whole entry, as a window may see it) |
| `clipboard:secret-formats-changed` | `clipboard/commands.rs`, `sync/commands.rs` | The token formats changed, here or by sync; windows re-read entries so secret hints match |
| `clipboard:active-ids` | `clipboard/commands.rs` | The entries now in the OS clipboard changed (payload: list of IDs) |
| `clipboard:copied` | `runtime/hotkeys.rs` | The copy shortcut captured an entry (copy popup) |
| `hotkeys:changed` | `runtime/hotkeys.rs` | A popup switch or shortcut changed (payload: `HotkeysConfig`) |
| `paste-popup:entries` | `runtime/hotkeys.rs` | Entries for the paste popup |
| `notification:show` | `runtime/notifications.rs` | Show the copy/paste toast |
| `notifications:changed` | `notifications/commands.rs` | The notification feed changed |
| `reminders:changed` | `reminders/` | A reminder was added, changed, finished, deleted or came due |
| `reminders:popup` | `reminders/mod.rs` | The reminder popup has something new to draw (to `link-popup` only) |
| `ui:cue` | `notifications/mod.rs` | Play a sound cue by name |
| `health:trouble` | `health.rs` | Saving started failing, or recovered (`None`) |
| `health:degraded` | `health.rs` | The process entered a degraded state |
| `updater:available` | `updater.rs` | A newer version was found |
| `updater:progress` | `updater.rs` | Download progress, one event per whole percent |
| `updater:ready` | `updater.rs` | The bundle downloaded and verified |
| `clock:offset-changed` | `sync/mod.rs` | The measured clock offset changed |
| `sync:status-changed` | `sync/mod.rs`, `sync/ws_listener.rs` | Connection state changed |
| `sync:signed-out` | `sync/mod.rs` | The session was cleared |
| `sync:device-revoked` | `sync/mod.rs` | The server reported this device as revoked |
| `sync:session-restored` / `sync:restore-gave-up` | `sync/mod.rs` | Outcome of a background session restore |
| `sync:oauth-ready` | `sync/mod.rs` | The OAuth handshake landed; a password is needed |
| `sync:history-merged` / `sync:notes-merged` | `sync/mod.rs` | Pulled/merged entries; the UI re-fetches |
| `sync:note-split` | `sync/mod.rs` | `{ id, copy_id }`: a note rewritten on two devices; this device's text is now in the copy |
| `sync:account-changed` | `sync/mod.rs` | The plan or the server's limits were read again |
| `sync:entry-queued` | `sync/mod.rs` | An item's sync state changed: it was put in the outbox, or a push for it ended |
| `storage:encryption-changed` | `storage/commands.rs` | Encryption at rest was turned on or off (payload: the new state); the UI re-fetches history for the badges |
| `sync:entry-skipped` | `sync/mod.rs` | A change was refused. Payload `{ client_id, label, code, reason }` |
| `sync:entry-synced` / `sync:note-synced` | `sync/mod.rs` | A push was acknowledged by the server |
| `sync:collect-settings` | `sync/mod.rs` | Ask React to hand down its `localStorage` settings. Payload `{ round }`, passed back to `sync_settings` |
| `sync:settings` | `sync/commands.rs` | The `localStorage` keys a settings round took from the account |
| `sync:device-presence` | `sync/ws_listener.rs` | A device went online or offline |
| `sync:devices-changed` | `sync/ws_listener.rs` | Another device of the account was removed, or connected and may be new |
| `sync:join-requested` / `sync:join-decided` | `sync/ws_listener.rs` | A join request was made / answered |
| `sync:invite-received` / `sync:invite-updated` | `sync/ws_listener.rs` | An addressed invite arrived / changed |
| `sync:invite-answered` | `sync/commands.rs` | An invite was answered on this device |
| `group:membership-changed` | `sync/ws_listener.rs` | Group membership changed |
| `group:updated` | `sync/ws_listener.rs` | The owner changed a group's icon or color; the Groups screen re-reads its list |
| `group:presence-changed` | `sync/mod.rs` | A group member's presence changed |
| `group:list-changed` | `sync/mod.rs` | The cached group list is different from before: the server answered, or it was dropped on sign-out. Screens re-read `groups_cached` |
| `group:comment-added` / `group:comment-removed` | `sync/ws_listener.rs` | A comment on a shared entry changed |
| `group:key-received` / `group:key-rejected` | `sync/mod.rs` | A group keyring arrived / failed its fingerprint check. `is_owner` on the first keeps the "is ready" toast to groups the user joined |
| `groups:join-code` / `sync:password-reset` | `lib.rs` | A deep link routed to a screen (section 4.6) |

Backend WebSocket messages (such as `device:online`, `settings:updated`,
`group:membership_changed`, `group:rekey`, `announcement:new` and `ping`) are received
by `ws_listener.rs`, not emitted to the webview directly; see section 4.6.

---

## 5. Frontend

### 5.1 Build & Entry Points

Vite is configured for a **multi-page build** (six separate HTML entry points -> six separate JS bundles):

| Window       | Entry HTML                                       | Entry Component    | Dimensions         |
| ------------ | ------------------------------------------------ | ------------------ | ------------------ |
| main         | `src/components/app/index.html`                  | `App.tsx`          | 920x560, resizable |
| copy-popup   | `src/components/copy-popup/copy-popup.html`      | `CopyPopup.tsx`    | Section 5.6, frameless |
| paste-popup  | `src/components/paste-popup/paste-popup.html`    | `PastePopup.tsx`   | Section 5.6, frameless |
| notification | `src/components/notifications/notification.html` | `Notification.tsx` | 320x104, frameless |
| link-popup   | `src/components/link-popup/link-popup.html`      | `LinkPopup.tsx`    | 392 wide, frameless |
| splash       | `src/components/splash/splash.html`              | `SplashScreen.tsx` | 320x122, frameless |

Dev server runs on port 1420 (fixed for Tauri dev mode).

### 5.2 Shared Types

**`types.ts`** defines the core `ClipboardEntry` interface matching the Rust struct, plus helpers:

```typescript
interface ClipboardEntry {
  id: string;
  type: "text" | "image" | "file" | "html"; // serde renames "kind" → "type"
  content: string;
  timestamp: number;
  pinned: boolean;
  labels: string[];
  name?: string; // e.g. "Image Mar 17, 2:45 PM"
}

type AppScreen = "clipboard" | "notes" | "groups" | "guide" | "account" | "settings";
type AppTheme = "dark" | "light";
```

Helpers: `timeAgo()`, `truncateText()`, `filePaths()`, `fileNameFromPath()`, `isImageFile()`, `isVideoFile()`, `isUrl()`, `classifyFileEntry()`, `deriveDisplayKind()`, `imageDisplayName()`, `resolveImageSrc()`, `htmlFragment()`, `htmlPlainText()`, `labelColorIndex()`, `labelColor()`, `setLabelColorIndex()`, `removeLabelColor()`, `renameLabelColor()`.

### 5.3 Shared Hooks

Reusable React hooks under `src/hooks/`, extracted to de-duplicate cross-screen logic and cut re-renders:

| Hook | Purpose |
| --- | --- |
| `useClickOutside` | Dismiss dropdowns/menus on an outside click |
| `useMultiSelect` | Multi-select state (selected ids, toggle, range-select, clear) |
| `useSelectionSummary` | Derived counts/metadata for the current selection |
| `useRelativeTime` | Relative timestamps driven by one shared ticker (not a timer per card) |
| `useLayoutTransition` | Animate the switch between the tiles and list layouts |
| `useFileMeta` | Batched + cached file preview / missing-file lookups (dedupes IPC across cards and popups). Keeps the latest 120 previews |
| `useImageSizes` | Pixel sizes and blurs of image entries, so a card has its height and a preview before its image loads |
| `useMediaQuery` | Whether a CSS media query matches, kept current |
| `useHotkeys` | The popup switches and shortcut labels, kept current by `hotkeys:changed`; defaults until Rust answers |
| `useReminders` | Every reminder, kept current by `reminders:changed` |
| `useGroupPeople` | Who is in each group and who is online, for the faces in the card menu and the full view. Reads again on `group:presence-changed` and `group:list-changed` |

#### Data ready before a screen opens

One screen is mounted at a time, so data read into `useState` is gone when the screen
closes. `src/kept.ts` holds the last answers in memory instead, one value per key, shared by
every component that uses it.

- **Drawing:** `useKept(key, fallback)` works like `useState` but starts from the last known
  value. The same content again redraws nothing.
- **Reading:** `src/reads.ts` names each read. `readInto` drops an answer that a later read
  or a sign-out has overtaken. A call within the read's maximum age waits for the one
  already running.
- **Ahead of time:** `usePrefetch` (once, in `App.tsx`) reads this device's data 300 ms after
  launch and the server's 1 second after the connection comes up. On return to the window it
  repeats the server reads older than 60 seconds, or 5 minutes for the cloud item count.
- **On hover:** the account button, a group's row and a comment button read what they open.
- **Sign-out:** `sync:signed-out` drops every key except those starting with `local:`.

Join requests from other people are not kept: another member may have answered them.

#### Showing a command error

Every surface that shows a rejected `invoke` goes through `userError(e, fallback)` in
`src/userError.ts`: `toastError` (and so every `deferDestructive` failure), the Groups and
Account screens' `errMsg`, the comment thread and `useUpdater`. Never render the raw
rejection string.

- A rejection that is already a sentence (capital first letter, final period) is shown
  as it is. This is how the Rust messages written for people reach the screen, and why
  the Account screen's two regexes on that text still work.
- An API failure (`<call tag> <status>: <detail>` or `<call tag>: <transport problem>`,
  built in `sync/client.rs`) is mapped by status: 401, 402, 403 (with a separate
  `email_unverified` message), 429 and 5xx each get one plain message, and a transport
  failure reads as offline. Any other status shows the server's `detail` only if it is a
  sentence.
- The three Rust spellings of "no session" (`not authenticated`, `not signed in`, `sync
  not enabled`) all become "Sign in on the Account screen first."
- Anything else falls back to the caller's own text.

### 5.4 Main App

**`App.tsx`** is the root of the main window. It owns:

- **`entries: ClipboardEntry[]`** - the full clipboard history state.
- **`notes: Note[]`** - note collection used by the Notes screen.
- **`screen: AppScreen`** - which screen is currently active.
- **`theme: AppTheme`** - dark/light mode (persisted to `localStorage`).
- **`undoSnapshot`** - snapshot for "undo clear history" (5-second window).
- **`activeClipboardId: string`** - ID of the entry currently in the OS clipboard.

**Initialization (on mount):**

1. Subscribe to `clipboard:new-entry` events (prepend to state, deduplicated by ID) and `clipboard:entry-moved` (move that ID's card to the front with the new payload).
2. Subscribe to `clipboard:entry-deleted` events (remove from state).
3. Subscribe to `clipboard:active-ids` events (update `activeClipboardIds` state).
4. Fetch `get_history` and `get_active_clipboard_ids` from Rust, **merge** with any entries already received via events. A rejected `get_history` is logged and retried twice, a second apart. If the last try also fails and no other read has landed meanwhile, a persistent error toast (key `history-load`) says so, rather than an empty list that reads as no history.

**Focus resync:**
Listens to `tauri://focus` on the main window. On focus, it re-fetches the full history from Rust to catch up on events missed while the app was in the background. This re-read and the one after `sync:history-merged` keep the current list when they fail, and take down the `history-load` toast when they succeed. Until one succeeds, a failed focus re-read raises that toast again, because the app shows one toast at a time and a later one may have replaced it.

### 5.5 Screens

#### Clipboard Screen (`ClipboardScreen.tsx`)

The main history view. Entries are grouped by day ("Today", "Yesterday", "Mar 6") and sorted within each label.

**Features:**

- **Layout toggle**: Tiles (CSS grid, variable heights) or List (full-width rows). Persisted to `localStorage`.
- **Sort**: Newest, Oldest, A->Z, Z->A, Type. Persisted to `localStorage`.
- **Filters** (`search-filter/SearchFilter.tsx`): persisted to `localStorage` (`sc-f-*`). The search text is not, on this screen, Notes or Groups, so it is empty again after a change of screen. The `Cloud` section and the `Mine` and `From others` chips are hidden while no account is signed in, which includes a session that is still restoring (`sync_get_user` returns nothing until it lands). Their saved choices then leave the list, the funnel badge and the filter strip alone, so they cannot narrow the history out of sight. They are kept, and apply again after sign-in.
- **Day groups**: Collapsible with animated transitions.
- **Toolbar**: Sort dropdown + layout toggle + clear-all button.
- **Empty state**: Placeholder naming the copy shortcut as the user set it (`useHotkeys`).
- **Only nearby cards are mounted**: see "Windowed card lists" below. A "You're all caught up" footer closes the list.
- **Memoized cards**: `EntryCard` (and `NoteCard`) are wrapped in `React.memo`, so typing in search or toggling selection does not re-render the whole list.

#### Image zoom (`common/ZoomImage.tsx`)

The clipboard and Groups viewers show an image with `ZoomImage`. Click zooms in on that spot
and back out, and the wheel or a pinch zooms by degrees. A zoomed image follows the mouse, so
the panel does not scroll. The viewer holds the zoom level, which the toolbar and Ctrl with
+, - and 0 also set. The position lives in `ZoomImage` and never goes through React state. The image is only ever
scaled, because one laid out at its zoomed size does not fit in the webview's graphics memory
and parts of it stay blank. An image over 9 megapixels shows a smaller copy until it is zoomed.

#### Windowed card lists (`common/VirtualColumns.tsx`)

The clipboard history and the Groups feed mount only the cards within 800 px of the visible
area. Blank group stands in for the rest, so memory does not grow with the scroll. The Notes
list still mounts every card.

- **Order**: cards fill each column top to bottom, as CSS `columns` does. `fillColumns()`
  settles every card's column for a whole day at once, and it changes only when the day's
  items, the column count or the width change. Mounting a card never moves another sideways.
- **Heights**: a drawn card is measured. A card that was never drawn is estimated
  (`cardHeight.ts` mirrors `EntryCard.css`, so change both together).
- **`ColumnStore`** keeps heights and columns while the list is off the screen, so closing
  the viewer returns to the same card.
- **Ordinary scrolling** is the webview's own, on its own thread. `scrollTracker.ts` only
  mounts cards, and never writes the scroll position until the list has stopped: a write cuts
  a trackpad's momentum short.
- **Pinning** (`SteadyScroll.tsx`): under a held scrollbar, or in a flick faster than about
  25 px per ms, the webview would paint a position before React has mounted the cards there.
  The visible area then becomes a sticky element and `scrollTracker.ts` moves the content
  inside it. Every day keeps its height meanwhile. Corrected heights land once the list has
  stopped, and it scrolls by the difference. A list inside it cannot use `position: fixed`.
- **Stand-ins** (`MovingCard.tsx`): from about 15 px per ms, new cards come in as a light copy
  of `EntryCard` without its chips and buttons. The real ones replace them when the list
  slows down. Cards have no entrance animation, which would replay at every mount.
- **Scrollbar** (`scrollPill.ts`): one pixel of it can be hundreds of pixels of list, so the
  cards glide to a dragged scrollbar. The visible thumb is drawn by the app and eases into
  place. The webview's own is transparent on these lists and still takes the clicks. The
  rail shows while the bar is hovered or dragged. Other scrollbars get theirs from `App.css`.

`reuseEntries()` keeps the entry objects already held when a re-read of the history finds
them unchanged, so a window refocus does not redraw the list.

#### Entry Card (`EntryCard.tsx`)

Renders a single `ClipboardEntry` with type-specific previews:

| Type | Preview |
| --- | --- |
| Text | The first 160 characters. Code, as guessed by `looksLikeCode()`, keeps its columns in the code font |
| Link | The site, then the full address, up to 12 lines |
| Image | `<img>` via `thumbSrc()` (a thumbnail for file-backed, data-URL for inline) |
| File (single image) | Image preview loaded async via `get_image_file_preview` |
| File (single video) | `<video>` with controls |
| File (single other) | One row with its icon and name |
| File (multiple) | A strip of up to 3 images with a "+N" badge, then up to 3 rows and how many more. Only images: one line of names in place of the rows |

`CardContent.tsx` draws text, links and files for the clipboard, the Groups feed and the stand-in.

**Interactions:**

- Click -> copy to clipboard, 1.5s "Copied!" feedback.
- The bin in the corner, shown under the pointer and hidden in select mode -> delete, with the same confirm and undo as the menu.
- Right-click -> context menu (Copy, Pin/Unpin, Save, Share to group, Labels, Expand/Collapse, Delete) via `CardMenu`.
- Relative timestamps update every 15 seconds.
- **"In clipboard" indicator**: Every entry currently in the OS clipboard gets an accent glow from its left edge and an "In clipboard" chip; a bulk copy marks the whole batch. In select mode the glow is dropped so only selected cards are orange. `AppState` tracks the ids (`active_clipboard_ids`) and pushes them to the frontend with the `clipboard:active-ids` event. `copy_entry`, `copy_entries`, `paste_entry`, the clipboard watcher and the copy shortcut handler update it.
- **Select mode ends after an action**: a bulk-bar action (copy, pin, save, cloud, delete, remove from group) runs and then leaves select mode. The labels and groups menus leave it when the menu closes after a tick, so several can be ticked at once. A click outside the cards and the bar, or `Esc`, also leaves it.

**Footer chip overflow**: The chip bar (type, pinned, saved, in-clipboard, user labels) uses `flex-wrap`. A measurement pass works out how many label chips fit on the first row and renders a "+N" overflow button for the rest. When all labels fit, no overflow button appears.

**Cloud sync indicator**: Each card can show a small cloud icon. It is *not* a field on the entry: the `sync_get_entry_states` command (`useEntrySyncStates()`) supplies the per-entry state, and the `show_sync_badges` setting gates the badge:

- Filled cloud - synced (a server id is mapped for this entry and it is up to date)
- Outline cloud - pending (in the outbox, not yet acknowledged)
- Red crossed cloud - refused (the server will not take the last change). Its tooltip gives the reason, from `Refusal::message` in `outbox.rs`. The menu offers "Upload to cloud", which tries again
- No icon - local-only (sync disabled, badges off, or entry predates sync enrollment)

#### Settings Screen (`SettingsScreen.tsx`)

Two panes: `SettingsNav.tsx` on the left lists six sections under a search box and stays
put, and the right side shows the page of the one that is picked. General is open first.
`SettingRows.tsx` holds the parts only this screen has: `Section` and `ShortcutRow`. Blocks,
rows, buttons and fields are the shared controls in `src/design/` ([`design.md`](design.md)). In a `ToggleRow` the whole row is the switch, and the `SubToggle`s under it fold
away while it is off. A row whose setting is not at its default carries a yellow asterisk
(`ChangedMark`), and the list marks every section that holds one; the defaults are in
`DEFAULTS`. Nothing on this screen roams except the token formats (Settings Sync, section 4.6).

Every page stays mounted and only the picked one is shown, so a query can look through all
of them: it marks each `.ui-row` that does not match with `data-hidden`, and the stylesheet
hides those rows and any block or section left without one. A row matches by its text, its
block's heading, and the block's `words`. The developer tools (`DeveloperTools.tsx`) sit
under Updates, below their switch, while `developer_mode` is on.

Among its settings (the screen is the full list):

- **`Keep history across restarts`**: on by default, per device. Off keeps only pinned, Saved, and cloud or group entries across a restart (History keeping, section 4.2). Setting `keep_history` in `settings.json`.
- **`Auto-save copied entries`**: on by default, per device. Tags each new capture Saved. Setting `autosave`.
- **`Move repeat copies to the top`**: on by default, per device. A copy of content already in history moves that entry to the top instead of adding another. Setting `move_repeats`. Images match only within a session, since their hash is not persisted.
- **`Keep password manager copies`**: on by default, per device. A copy a password manager marked private is kept as a secret; off, it is not kept (section 4.3, `secret.rs`). Setting `keep_password_manager_copies`, read by Rust on each marked capture.
- **`Detect secrets and keys automatically`**: on by default, synced. Keeps a copied key as a secret and names it by how it starts. Its list folds away while it is off. Setting `secret_formats` (section 4.3, `secret.rs`).
- **`Reminder popup for links`**: on by default, per device. Offers a reminder when a link is copied (section 4.5.1). Setting `link_reminders`.
- **`Close to system tray`**: hide to the system tray on close instead of quitting. On in a new install, off when unset. Setting `close_to_tray`.
- **`Start minimized`**: launch hidden in the tray, except on the very first launch. On in a new install, off when unset. Setting `start_minimized`.
- **`In-app popup`**: master switch (`notification`) plus one each for the copy and paste notifications (`notif_copy`, `notif_paste`).
- **`Copy popup`** / **`Quick paste popup`** and their shortcut rows: the popup switches and the press-to-record shortcuts (`ShortcutRecorder.tsx`), all written through the `hotkeys_*` commands (section 4.7, `hotkeys.rs`).
- **`Layout`**, one for each popup: `tiles`, `preview`, `cards`, or for the copy popup also `compact`, per device. A saved choice that is no longer offered counts as the default. Settings `copy_popup_layout` (default `tiles`) and `paste_popup_layout` (default `cards`). The popup under the choice is the real one with made-up entries (`PopupLayoutRow.tsx`, section 5.6).
- **`Keyboard controls`**: on by default, per device, for both popups. Off, keys only search and close, and the numbers on the entries are gone (section 5.6). Setting `popup_keys`.
- **`Sync badges on cards`**: toggle for the per-entry cloud icon on cards. Setting `show_sync_badges`.
- **`Encrypt history and notes`**: off by default, per device. Seals the text columns of `app.db` under a key in the OS keychain (section 7.1). Setting `encrypt_at_rest`, written by `storage_set_encrypt_at_rest` rather than `set_setting`, since the rows have to be rewritten with it.

> Cloud-sync auth (login/logout), the connected-devices list and presence, sync status and the realtime/manual mode control live on the **Account screen** (`AccountScreen.tsx`), not here.

#### Notes Screen (`NotesScreen.tsx`)

- **Rich-text editing**: Formatting toolbar with headings, lists, quotes, code, and inline styling.
- **Clipboard/label embeds**: Insert clipboard references and labels into note content.
- **Auto-save**: Debounced save while typing plus flush-on-unmount behavior.
- **Pinning and labels**: Pin notes and assign shared labels.
- **Filtering**: Search and filter notes by query, labels, date range, and pin state, plus the Clipboard Screen's cloud, group and owner filters, which follow its signed-out rule.
- **Bulk actions**: Multi-select delete/pin/group operations.

#### Groups Screen (`groups-screen/GroupsScreen.tsx`)

A dedicated sidebar screen (`screen === "groups"`) and the single home for sharing.

- The middle pane is the feed of the selected group. It uses the same preview components
  as the clipboard screen, with its own search, sort and tiles/list layout.
- The feed is in the order items were shared into that group, and its days and date filter
  follow the same time. An edit does not move an item; sharing it again does. Without a known
  share time it uses when the item was copied, or when the note was edited.
- Feed membership is server truth only:
  `entryShares["clipboard:{id}"].includes(group.id)`.
- The left pane (`GroupList.tsx`) lists the user's groups, first those where another
  member is online. Above them are a search over group and member names, and quick filters.
  Three rows stay at the end, one open at a time: **Invites**, with the invites and join
  requests to answer, which is gone when there are none; **Create a group**
  (`NewGroup.tsx`); and **Join a group**. While a group is being made the list above folds
  away and the column does not scroll, only the icons in the form do. The new group starts
  without earlier items for new members, and its row then offers its code, its link and an
  invite by email (`InviteRows.tsx`, shared with the right column) until it is closed.
- The screen opens on the group opened last on this device, or on the one before it when
  that is gone (`openedGroups` in `reads.ts`). A list that cannot be read yet does not
  make it forget. Until a group was opened, the middle offers the groups to open
  (`GroupsStart.tsx`), without the search bar and the right column. Without any group the
  left pane is the whole screen: a line of text and the same rows.
- Both side panes can be dragged wider and give way when the window is narrow, so that the
  feed keeps `FEED_MIN`. Without room for all three, the right pane folds behind a top bar
  button and opens over the feed. A narrow feed shows one column of cards, and its rows take
  two lines.

The right pane (`GroupPanel.tsx`) holds the people and settings of the selected group. Its
header (`GroupHead.tsx`) counts by type the items of the group that are on this device,
whatever the feed is filtered to. Below it:

- **People** - the owner's crown, `Waiting for the key` for members nobody has wrapped a key
  for yet, and a dot while online. A person's menu has **Remove from group** (owner only, which
  triggers the rekey). With signed sharing on it also has **Security code**, which opens
  `MemberSecurity.tsx` under the row. The row reads **Verified** after a comparison and
  **Security code changed** when there is something to confirm. More than six people get a
  search.
- **Invite** - the invite code with copy code and copy link, invite by email, and the invites
  sent for this group that nobody answered yet, each with a button to withdraw it.
- **Items** - **Copy new items in** (`group_set_autocopy`) and **Share new items out**, whose
  rules (`ShareRules.tsx`: content, Types and Labels) build the `SendFilter` (`group_set_send_filter`). Both are
  off by default, so nothing flows without an explicit choice. **Show removed items** is
  for this device's view of the feed.
- **New members** (owner only) - whether they can read earlier items, and whether any member
  may let people in.
- **This group** - **Delete** for the owner and **Leave** for anyone else. Both ask first and
  can be undone for a moment.

A button in its header opens the icon and color picker (owner only). The choice is a draft
until **Save** sends it with `group_set_appearance`; **Cancel** and Escape drop it.

It owns the live subscriptions `group:presence-changed` and `group:list-changed` (both
re-read `groups_cached`, no network), `group:membership-changed`, `group:updated`, `group:key-received`, and the
invite events. A group's tile comes from `GroupAvatar.tsx`: a soft tint of the owner's
color with the icon in it, where this build knows the keys, else a pick hashed from the
group id. The pick draws only from the first `AUTO_ICONS` (26) and `AUTO_COLORS` (16)
entries, so adding picker options never restyles a group with no choice of its own.
Each list row shows the other members as faces (`MemberFaces.tsx`: initials or picture
in a per-person tint, a green dot while online, "+N" past three) and a crown on groups
you own.
Account-level sync management stays on the Account screen: login/logout, the enable
toggle, server URL, devices, storage and the cloud sync mode.

#### Walkthrough (`Walkthrough.tsx`)

A dialog with a silent, captioned video of the app and a list of its parts. It opens by itself while the setting `walkthrough_pending` is on. `first_launch.rs` turns that on for a new install, and closing the dialog turns it off, so a walkthrough cut short by a quit comes back at the next launch and an update never shows it. **Watch the video** in the Guide opens it at any time. The video is `public/walkthrough/walkthrough.mp4`, recorded from the app with made-up content. The start of each part is in `chapters.ts`, which has to change with the video. The dialog reads the whole file into a `blob:` address before it plays, because a packaged app serves its files without byte ranges and a video cannot jump without them.

#### Guide Screen (`GuideScreen.tsx`)

What the app can do, opened from the question mark in the sidebar, or from the Clipboard screen while it is empty. Two panes, as in Settings: the topics on the left (`SectionList` in `SettingsNav.tsx`), and the steps of the open one on the right, each with a picture, then a list of the smaller features (`more`). Everything it says is in `guide-screen/topics.tsx`. The popup shortcuts are drawn as the user set them (`useHotkeys`), and so are the keys of each popup (`popup_keys`) and what a click on a card does (`useCardClickAction`).

The pictures are screenshots of the app with made-up data, `public/guide/<picture>-dark.webp` and `-light.webp`, 1280x680. They do not follow the app, so retake the ones that show a part you change.

### 5.6 Popups

Each popup is split in two. `CopyPopup.tsx` and `PastePopup.tsx` hold the state, the keys and the window. `CopyPopupView.tsx` and `PastePopupView.tsx` only draw what they are given, in the layout picked, so Settings shows the same components as a preview. What both draw alike is in `popup-parts/`. The layout, and whether the keyboard controls are on, come with the event that opens a popup, read from `settings.json` in `hotkeys.rs`, so the first frame is already the right one.

#### Copy Popup (`CopyPopup.tsx`)

Shown after the copy shortcut (default Ctrl+Shift+C) near the cursor, unless the copy popup is off in Settings. It shows:

- What was copied: its type and length, its text up to 200 characters, a picture or video, or a mask for a secret.
- The labels and groups it is in.
- Pin, Labels, Secret (text only), Share and Delete. Labels and Share open a list of chips in place of the preview, or under the bar in `compact`.

It listens to `clipboard:copied`. It measures itself once it has drawn, and a picture once it has loaded, then asks for that height in `present_copy_popup`, so it never changes size in view. A later change, such as an open list, goes through `resize_copy_popup`. It closes on blur (`tauri://blur`), Esc or its close button.

#### Paste Popup (`PastePopup.tsx`)

Shown on the paste shortcut (default Ctrl+Shift+V) near the cursor, unless the paste popup is off in Settings. It lists the recent or the pinned entries.

Keys depend on where the keyboard is. The popup opens on the list, not in the search box:

| Key | On the list | In the search box |
| --- | --- | --- |
| 1 to 9, then 0 | Pastes one of the first ten entries; with Alt, also removes it from Recent | Typed |
| A letter | Goes to the search box and starts a search | Typed |
| Space | Opens or closes the preview in `tiles` | Typed |
| Up, Down | Moves the selection, by a row of three in `cards` | The same, and goes back to the list |
| Left, Right | Moves the selection in `cards` | Moves the text cursor |
| Enter | Pastes the selected entry; with Alt, also removes it from Recent | The same |
| Tab | Switches between recent and pinned | The same |

With `Keyboard controls` off in Settings, every letter and digit goes to the search box, Esc closes, and no other key in this table does anything. The same switch turns off the letter keys of the copy popup.

Pointing at an entry selects it at once in `tiles` and `cards`, which put its buttons on the entry itself, and after a short rest in `preview`, where the way to the buttons leads over other entries.

It listens to `paste-popup:entries`. Rust sizes the window before it shows, with `paste_popup_size`, for up to ten entries; more of them scroll. Searching does not change the size. The first entries are drawn before the popup shows and the rest right after, and an entry is drawn again only when it changes, as there can be 200. It closes on blur or Esc.

#### Reminder Popup (`LinkPopup.tsx`)

What it shows and when it closes is in section 4.5.1. It reads its content with `link_popup_content` when `reminders:popup` arrives and once when it loads, draws it, then calls `present_link_popup` with the height, so the window never appears with the previous content in it. `WhenPicker` and the note styles (`common/stickyNote.css`) are shared with the Reminders screen.

### 5.7 UI Components

| Component           | Purpose                                                                                                                                                                                   |
| ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Sidebar`           | Navigation (6 screens: clipboard, notes, groups, shortcuts, account, settings) + notifications bell + theme toggle. Icon-based, fixed position. The account button is `AccountStatus`: the user's avatar ringed in the `SyncIndicator` colour, the same state as the dot on the Groups button. The Groups button (`GroupStack`) piles the first three groups' tiles from `groups_cached`, each tilted and nudged by a hash of its id, re-read on `group:list-changed`, and shows a plus with none. Hover shows a card from `sync_get_status`, `sync_list_devices` (every device's `rtt_ms`, this one's included, timed by the server) and `sync_get_quota` (the last two reused for 60 s), with Retry while offline; a click goes to the Account screen, as does the plain icon shown signed out. |
| `OfflineBar`        | Amber strip under the title bar, only while signed in and `sync:status-changed` says disconnected for more than 4 s. Shows `pending_count`; Retry calls `sync_reconnect` (restarts the socket, skipping the backoff); dismissed until the state changes. |
| `StatusPill`        | How many items are in the list, after the filters and the search: by type, pinned, saved and in all. Drawn by `ClipboardScreen` with the list, so it is gone while an entry is open. |
| `CardMenu`          | Right-click context menu (Copy, Pin/Unpin, Save, Share to group, Labels, Expand/Collapse, Delete). Portal to body. Uses direct DOM positioning in `useLayoutEffect` to avoid first-render flash at (0,0). Share to group and Labels each open a side menu beside their row, on the left when the right has no room. A press or a scroll outside it closes it, and so does Escape. |
| `SidePicker`        | What both side menus hold: a search box over a list with each active row highlighted. The box keeps the focus; Up, Down and Enter pick a row. For labels, a typed name that does not exist yet can be added, under the rules in `labelNames.ts`. |
| `ToastNotification` | One timed message with an optional action, usually Undo. The action drains with the time that is left. |
| `Notification`      | Small bottom-right toast showing "Copied" or "Pasted" with dynamic icon. Separate webview window.                                                                                         |
| `TooltipPortal`     | CSS-driven tooltips via `data-tooltip` attributes.                                                                                                                                        |
| `WindowControls`    | Frameless window buttons (minimize, maximize/restore, close).                                                                                                                             |

---

## 6. Data Flows

The background capture pipeline and the two global-shortcut flows are described
step-by-step in the Runtime Module above (`clipboard_watcher.rs`, `hotkeys.rs`).

### 6.1 Frontend State Sync

```mermaid
flowchart TB
    rust["Rust Backend"]
    rust --> newe["clipboard:new-entry"]
    rust --> dele["clipboard:entry-deleted"]
    rust --> active["clipboard:active-ids"]
    newe --> prepend["prepend to entries[]"]
    dele --> filter["filter out by id"]
    active --> updateid["update activeClipboardId"]
    filter --> focus["tauri://focus (main window)"]
    focus --> refetch["re-fetch get_history()<br/>merge with existing"]
    prepend --> rerender["React re-render"]
    updateid --> rerender
    refetch --> rerender
```

### 6.2 Cloud Sync - Push (Local Capture -> Server)

> Route, headers and response shape are the wire contract:
> `orange-copy-paste-clipboard-backend/docs/architecture.md`.

```
capture_clipboard_change() → history.push(entry)
         │
         └──► SyncClient.on_new_clipboard_entry(entry)
                    │
                    ├─ apply_send_rules: record a state for each matching group
                    ├─ write the outbox row
                    │
                    └──► send_entry(key)   [background runtime, one task per key]
                    │
                    ├─ read the item, its groups and their keys as they are now
                    ├─ cek = crypto::random_key()
                    ├─ crypto::encrypt(cek, content, aad=client_id)
                    ├─ crypto::encrypt(cek, metadata_json, aad=client_id)
                    ├─ wrap cek under UMK ("personal") and under each target group key
                    │
                    ├─ online? ──► push to server (see wire contract)
                    │              accepted: write the id map row, clear the outbox row
                    │              refused:  keep the row with its reason code
                    │
                    └─ offline? ─► the row stays, and the next flush sends it
```

### 6.3 Cloud Sync - Pull (Server -> Local)

```
On startup / reconnect:
  pull delta after {last_cursor}, paginated (route/params: see wire contract)
         │
         ▼ (removals first, then entries)
  drop_group_entry(group_id, client_id, entry_type, by_author=author==remover)
         │   an entry withdrawn and later re-shared carries a server_ts newer
         │   than its own removal record, so this order converges on the live
         │   copy and the reverse order deletes something still shared
         │
         ▼ (for each entry in response)
  cek = unwrap_key(UMK, wrapped_keys["personal"])       ← own entry
        or unwrap_key(group keyring, wrapped_keys[group_id])  ← shared entry
  crypto::decrypt(cek, encrypted_content, aad=client_id) → plaintext
  crypto::decrypt(cek, encrypted_metadata) → { groups, label, pinned }
         │
         ├─ client_id already in local store?
         │     └─ Yes → compare server_ts; apply if newer (LWW)
         │     └─ No  → insert as new entry
         │              keep client_id as its id, record in the id map
         │
         │              (each store writes its row as it merges)
         ├─ emit sync:history-merged (or sync:notes-merged) → React re-render
         └─ advance the server cursor to last_server_ts (see wire contract)
              next_cursor when the server sent one - it is already clamped to
              the point both streams are complete to, so it can be behind the
              newest entry received - otherwise the newest row seen either side

Repeat until next_cursor = null
```

A row this device wrote (`device_id` matches) is skipped as an echo. A restore sweep
walks the same pages from no cursor, merges only rows missing here, and never moves
the cursor (section 4.6).

### 6.4 Cloud Sync - Realtime (WebSocket -> Local)

```
WebSocket entry event received (event/payload shape: see wire contract)
         │
         ▼
  Same as Pull path above for the single entry
  (skip if entry originated from this device_id;
   skip personal entries in manual mode — Sync now will bring them)

  A delete arrives as the same event carrying a tombstone marker:
         │
         ▼
  Find entry by client_id → history.remove(local_id)
  emit clipboard:entry-deleted → React removes from state
```

---

## 7. Persistence & Storage

### 7.1 The database

Everything the app cannot regenerate lives in one SQLite file, `{app_data}/app.db`
(`storage/`). Files that are large or that another program needs to open stay files:
images, received files, note attachments, `settings.json` and the window geometry.

**One connection, written through.** `storage::Db` holds a single `rusqlite`
connection behind a mutex. Each store keeps its in-memory `Vec` as before and, inside
the same method that mutates it, writes exactly the rows it touched: the store's own
lock first, then the database lock for the statements of that one mutation, never the
other way round. There is no dirty flag, no timer and no whole-file rewrite; a crash
loses at most the mutation in progress.

**Durability.** WAL journal, `synchronous = FULL` (a committed transaction is on the
platter), `foreign_keys = ON`, `temp_store = MEMORY`, a 5s busy timeout. `Db::write`
wraps every call in a transaction, so a mutation that touches two tables lands whole
or not at all, and reports the outcome to the health write notice (section 4.8).
`FULL` means every commit waits on an fsync, so nothing the user is watching for may
sit behind a write: the copy popup goes up before the push (`clipboard_watcher.rs`, section 4.7), and anything
else that needs to feel instant should follow that order rather than lowering the pragma.

**Failure.** A write that fails updates memory anyway and is logged; the app keeps
working with what it has, and the user is told once failures last. If `app.db` will
not open at startup, `Db::open_in_memory` stands in for the session, the log says
so, and nothing touches the file.

**Schema.** `storage/schema.rs` creates the tables and bumps `PRAGMA user_version`;
a newer file than the build knows is refused rather than guessed at.

| Table | Rows | Written by |
| --- | --- | --- |
| `entries` | One clipboard entry: `id, kind, content, ts, pinned, name, labels` (JSON), `enc` | `ClipboardHistory` |
| `notes` | One note: `id, title, content, created_at, updated_at, pinned, labels` (JSON), `enc` | `NoteStore` |
| `notifications` | One feed row: `id, created_at, read`, and the whole record as `data` (JSON) | `NotificationStore` |
| `reminders` | One link to come back to: `id, url, note, due_at, created_at, fired_at, done_at, enc` | `ReminderStore` |
| `sync_entries` | The id map, one row per entry key: `server_id, shares, remote, owner, arrival, unpushed, deleted_marker` | `IdMap` |
| `sync_outbox` | One item the server still has to hear about per row: `key, action, created_at, touched_at, refused, refused_at, dismissed` | `Outbox` |
| `sync_work` | One `(key, kind)` per download under way | `PendingWork` |
| `kv` | `sync_state`: the sync state as JSON | `SyncStateStore` |
| `kv` | `groups`: the group list as last read, so a launch shows it before the server answers. No invite codes. Dropped on sign-out | `sync/saved_groups.rs` |
| `sync_vault` | What signed sharing remembers: pins, member lists, item versions. Empty while it is off. Holds no key in the clear | `SignedSync` |

**Encryption at rest** (`storage/cipher.rs`, off by default). With the setting
`encrypt_at_rest` on, `entries.content`, `entries.label`, `notes.title`,
`notes.content`, `reminders.url` and `reminders.note` are sealed with AES-256-GCM before they are written, and `enc = 1`
marks the row; the additional data names the table, row id and column, so a value
cannot be moved to another row. The key is 32 random bytes in the OS keychain
(`db_key:_install`, the keychain helpers of section 4.6), never in the file or in `settings.json`. Each store
holds the cipher and seals in `upsert_entry` / `upsert_note`; a row it cannot open on
load (no key, or another key) is skipped with a warning and left in the table. The
entry and note structs carry `encrypted`, what the row on disk is as of the write that
stored it, which the card shows as the shield badge. Done in the app rather than by a
page cipher so the engine stays swappable and each row can say whether it is sealed.

Not covered, by design: the columns the list is ordered and grouped by (`ts`, `kind`,
`pinned`, `labels`), the sync tables, and the files under `images/`, `received-files/`
and `note-attachments/`. The threat is a copied `app.db`, not a copied folder.

Turning it on or off is `storage_set_encrypt_at_rest`: on stores the key first, then
rewrites every row (`persist_all` on each store), writes the setting, and runs
`VACUUM` plus a WAL checkpoint so the pages that held the plaintext are gone; off
rewrites in plain text, writes the setting, then deletes the key. A rewrite that fails
leaves the setting as it was, so the next launch retries. At startup
(`cipher::at_startup`): setting on and a key, use it; setting on and no key, make and
store a new one and log that the old rows are unreadable; setting on and a keychain
that will not answer, run without it this launch (sealed rows skipped, new rows plain,
`storage_encryption_active` false and the Settings screen says so); setting off and a
key still stored, a turn-off that did not finish, completed after the loads
(`commands::finish_turning_off`).

**Secrets are always sealed.** With encryption at rest off, a secret's row is still
sealed, under a second key (`secrets_key:_install`, made at the first startup by
`cipher::secrets_at_startup`), kept apart from `db_key` because turning encryption
off deletes that one. `row_cipher` picks the key per row: the at-rest key when set,
else the secrets key for a secret, else none; a row the at-rest key will not open is
tried with the secrets key. Tagging or untagging a secret rewrites its row
(`write_meta` falls through to `write_rows` when the sealed state must change). A
keychain that cannot store the key leaves secrets unsealed for that launch, logged.

**Images and files.** Image entries store an absolute file path, never bytes: on
`push()` a data-URL image is written to `images/{id}_{label}.{ext}` at once, and the
frontend reads it through Tauri's `convertFileSrc()` asset protocol. A removed entry's
image or received-files folder is deleted once the write dropping its row has landed
(`gone_files`); nothing scans the directories.

### 7.2 Storage Locations

| What               | Location                               | Format                                                           | When Saved               | When Loaded        |
| ------------------ | -------------------------------------- | ---------------------------------------------------------------- | ------------------------ | ------------------ |
| History, notes, notifications, sync records | `{app_data}/app.db` | SQLite, tables in section 7.1                           | On every mutation        | On startup         |
| Image files        | `{app_data}/images/{id}_{label}.{ext}` | Raw binary image bytes (PNG/JPEG/WebP/etc.)                      | On push to history       | Via asset protocol |
| Received files     | `{app_data}/received-files/{client_id}/` | Files/folders extracted from a synced file entry's ZIP blob    | On pull of a file entry  | Via asset protocol |
| Note attachments   | `{app_data}/note-attachments/{images,files}/` | Raw bytes of images/files pasted, dropped, or attached in a note | On attach (`save_note_image`/`save_note_file`) | Via asset protocol |
| Settings           | `{app_data}/settings.json`             | JSON object `{ key: value }`                                     | On `set_setting`         | On startup         |
| Window geometry    | `{app_data}/window-state.json`         | `{ x, y, width, height, maximized }`                             | On every move/resize     | On startup         |
| App log            | `{app_data}/logs/app.log` (+ `.1`, `.2`), or the folder chosen in Settings | One line per record: UTC time, level, target, message (section 4.8) | On every record         | Never              |
| Theme preference   | `localStorage.sc-theme`                | `"dark"` or `"light"`                                            | On toggle                | On mount           |
| Layout preference  | `localStorage.sc-layout`               | `"tiles"` or `"list"`                                            | On change                | On mount           |
| Sort preference    | `localStorage.sc-sort`                 | `"newest"` / `"oldest"` / `"a-z"` / `"z-a"` / `"type"`           | On change                | On mount           |
| Label names        | `localStorage.sc-labels`               | JSON string array                                                | On label edits           | On mount           |
| Label colors       | `localStorage.sc-label-colors`         | JSON object (`label -> LOOK_COLORS key`, or a palette index from before) | On color change | On render |
| Label icons        | `localStorage.sc-label-icons`          | JSON object (`label -> LOOK_ICONS key` or `dot`); unset shows `tag` | On icon change           | On render          |

**Importing the pre-SQLite files** (`storage/import.rs`). A build before `app.db`
kept `history.bin`, `pinned_entries.bin`, `notes.bin` and `notifications.bin`
(MessagePack) and `id_map.json`, `sync_pending.json`, `sync_pending.inflight.json`,
`sync_pending_work.json` and `sync_state.json`. On the first launch of this build each
file still carrying its name is read the way the old build wrote it, written into its
table in one transaction, and only then renamed `<name>.migrated`, so a launch that
dies halfway reads it again next time. The old build's siblings go with it: `.bak`
stands in when the file itself will not parse, `.sealed.quarantine` and a
`.quarantine` newer than the file are folded in by id, and every one of `.bak`,
`.bak.prev`, `.quarantine`, `.sealed.quarantine`, `.pre-recovery`, `.pre-upgrade`,
`.folded` and `.retired` is renamed with its file. A file that will not import is left
in place and logged; nothing is deleted.

`pinned_entries.bin` is older still. `ClipboardHistory::load_legacy` folds it in with
the saved copy winning by id, and with the old build's Keep history off treats
`history.bin` as stale, unless a `.pre-upgrade` or `.folded` marker says a later build
already folded the two.

**What the folder keeps** (`storage::import::remove_retired`). On the first launch
after the import, once the database opened from disk and nothing was left to import,
every `*.migrated` file is deleted, and so are the files older builds wrote that
nothing reads: `history.json`, `pinned_entries.json`, `note-images/`, `boot_id.txt`,
`sync_settings_local.json` and `crash.log`. Anything else in the folder
is left alone. After that, `{app_data}` holds exactly:

| Entry | What |
| --- | --- |
| `app.db`, `app.db-wal`, `app.db-shm` | The database and SQLite's write-ahead log and shared memory (section 7.1) |
| `app-backup.db` | A copy from before the account moved to format 3. Deleted after 14 days (section 4.6) |
| `images/` | Clipboard image files |
| `thumbs/` | Card-sized copies of those images. Safe to delete; made again on demand |
| `received-files/` | Files extracted from synced file entries |
| `note-attachments/` | Images and files attached to notes |
| `logs/` | `app.log` and up to two rotated copies (section 4.8), unless the user chose another log folder |
| `settings.json` | App preferences |
| `window-state.json` | Main window geometry |

**Sync note**: the sync tables are not safe to clear by hand. The outbox holds deletes
the server has not had yet, and the id map holds the markers that keep items deleted
while signed out off this device; without them those items come back. Losing the sync
state causes a full re-pull from the server on the next startup.

### 7.3 Where `{app_data}` is

`{app_data}` is the data folder in use. It is the standard folder unless the user chose another one in Settings. Tauri resolves the standard folder from the bundle `identifier` in `tauri.conf.json`: on Windows `%APPDATA%\<identifier>\`, on macOS `~/Library/Application Support/<identifier>/`, on Linux `~/.local/share/<identifier>/`. The identifier is `io.github.notrover.orange-copy-paste`.

**Ask `folders::data_dir`, never tauri.** `folders.rs` knows both folders from the first
lines of `run()`. Tauri's `app_data_dir()` is always the standard folder, so a file saved
there is lost to a user who moved their data. The webview may load files only from the
standard folder (`assetProtocol` in `tauri.conf.json`), so `allow_media` adds the three
media folders of another one at startup.

**`folders.json`** stays in the standard folder, and is there only while something in it
differs from the standard:

| Key | What |
| --- | --- |
| `data` | The data folder, when it is not the standard one |
| `logs` | The log folder, when it is not `{app_data}/logs` |
| `next` | A move the next start finishes: `{ data, take }`. `take` uses the data that is there |
| `leftovers` | Old copies still to delete |

If the file is there and cannot be read, the app shows the startup error and does not
open. Opening would show an empty app beside the user's data.

**Moving the data.** The database is open while the app runs, so a move has two steps:

1. `folders_move_data` copies `images`, `thumbs`, `received-files` and
   `note-attachments`, writes `next`, and restarts.
2. `folders::settle` runs at that start, once no other copy of the app runs and before
   anything is opened. It copies what is missing or has changed, deletes what is no longer
   in the old folder, runs `PRAGMA quick_check` on the copied database, and only then
   writes `data`.

Until `data` is written the old folder is in use and unchanged. A move that fails deletes
its half-made copy and is not tried again. Either way a notification says how it went, and
the window opens even with Start minimized on. Once the database has opened from the new
folder, `clear_leftovers` flushes each new file to the drive and deletes the old copy. It
deletes only names the app makes (`ours`), so a user's own file in the folder stays.

Rows name the folder their image or received file was saved in. Loading the history
rewrites those paths to the folder in use (`externalize_images`).

**Which folders are allowed.** A picked folder that is empty, or already holds the app's
data, is used itself. In any other, the app makes `Orange Copy Paste`. `vet_data` refuses:

- a folder inside the data or log folder in use, or inside the installation folder
- a folder the app cannot write to, or a drive without the space
- on Windows, a network folder, where SQLite's write-ahead log is not safe

**A folder that is not there**, such as on a drive that is not connected: the app waits
10 seconds, then asks whether to try again. On No it offers the standard folder, which
clears `data`, or closes. A missing log folder falls back to `{app_data}/logs` for that
run.

#### The identifier-rename migration

**Temporary migration.** The identifier was `com.spect.orange-copy-paste` up to v0.3.7;
v0.3.8 renamed it.

- `migrate_legacy_app_data` in `lib.rs` runs on the first launch of a renamed build,
  before any store loads. It copies the old identifier's folder into the new one.
- It copies rather than moves, so the old folder stays as a backup. It runs only
  while the new folder is still empty, so it does nothing on every later launch.
- `migrate_legacy_webview_storage` (Windows only) does the same for `localStorage`.
  WebView2 keeps its profile outside `{app_data}`, in
  `%LOCALAPPDATA%\<identifier>\EBWebView\`, and only `Default\Local Storage` in it
  holds user data. It copies that folder, without leveldb's `LOCK` file, and only
  while the new profile has no `Local Storage`, so it never overwrites or merges.
- It runs in `run()` before the tauri Builder, not in `setup`: tauri creates the
  `tauri.conf.json` windows, and WebView2 its profile with them, before `setup`
  runs. It copies into a staging folder beside the target and renames it into place,
  so a failed copy leaves no partial store.
- Both log their outcome once `setup` has attached the log file.
- Installs that ran v0.3.8 or later already have a new profile, so the
  `localStorage` copy skips them by design. For a signed-in user the roaming
  `localStorage` keys (see Settings Sync) come back at the first settings round,
  unless an older build's settings push from the reset PC wrote its empty values
  over the account; the per-device ones, such as the notes layout and sort order,
  stay at their defaults.
- The OS keychain is **not** keyed by the identifier, so sign-in state carries over
  on its own.
- The install directory, autostart entry and uninstall registry key are keyed by
  `productName` ("Orange Copy Paste", unchanged). An update upgrades in place with no
  duplicate entries.
- Both shims are temporary and go together. They are meant to be removed a few
  stable releases after the rename, once no install still holds data under the old
  identifier.

**Why:** `{app_data}` and the WebView2 profile are both keyed by the identifier. The
rename alone would point a renamed build at an empty folder and an empty profile, and
the user's history, notes, settings and on-screen preferences would look wiped. The
old files would be orphaned, not gone.

### 7.4 The Windows installer's window

The installer is tauri's NSIS one, with the app's own window in front of its pages. There
is no second program: the app draws that window too (`src-tauri/src/setup/`).

1. Before the first page, `ShowSetupWindow` in `windows/installer-hooks.nsh` unpacks the
   app to the installer's temporary folder and runs it with `--setup-window <installer>`.
2. The window asks for the three folders. The checks are the ones Settings uses
   (`folders::before_install`). On a PC that has the app or its data already, those folders
   are shown but not asked for. Settings moves them.
3. On Install, the window runs the same installer again with `/S /D=<folder>`. That closes
   the app if it is open, copies the files, and makes the shortcuts and registry entries.
   The button fills as the program file grows.
4. The window writes `folders.json`, checks for WebView2, and offers the desktop shortcut
   and Run on startup.
5. It exits with 0, and the first installer quits without showing a page.

**If the window cannot be used**, it exits with another code and the standard NSIS pages
show instead. That happens when Direct2D fails, when a screen reader runs and in high
contrast mode, because a window drawn by hand has no controls to read aloud or recolor.

**In-app updates never open it.** The updater passes `/P`, which the hook lets through, and
NSIS updates in place as before. The same goes for a silent install (`/S`).

**Run on startup.** The app turns it on at its first launch. When the user turned it off in
the window, `no-run-on-startup` in the data folder tells that launch not to
(`first_launch::runs_on_startup`), and is deleted there.

**Uninstalling.** "Delete the application data" deletes the standard folder. For the folders
a user chose, the uninstaller first runs the app with `--remove-data`, which deletes only
what the app made.

**Why Direct2D and not a page:** the app's pages need WebView2, which may be missing while
it installs. **Why a second, silent run:** it is the install that updates already rely on, so
there is one path to keep working.

---

## 8. Tauri Configuration & Permissions

### 8.1 Windows

Only `main` and `splash` are declared in `tauri.conf.json`. The four popups (copy-popup, paste-popup, notification, link-popup) are created programmatically at startup in `runtime/popup_windows.rs`.

Every window has the same `additionalBrowserArgs`, because WebView2 will not start two
webviews of one app with different arguments. The popups read theirs from
`tauri.conf.json`. The arguments are Tauri's defaults plus these, which keep Chromium from
holding on to images that were scrolled past:

| Argument | Why |
| --- | --- |
| `--disable-gpu-rasterization` | Drawn on the GPU, images stay in a graphics cache of about 900 MB |
| `--enable-low-end-device-mode` | Caps the decoded image cache at 64 MB instead of 512 MB |
| `--disable-rgba-4444-textures` | Keeps full color, which the mode above would reduce to 16 bits |
| `--force-gpu-mem-available-mb=64` | Bounds the graphics memory for drawn parts of the page |
| `--enable-zero-copy` | Skips a second copy of each drawn part |

On Linux, `tauri.linux.conf.json` replaces the window list with `main` alone, so the splash is never created, and `popup_windows.rs` skips the notification window and the reminder popup. All three are transparent always-on-top windows placed in a corner, which native Wayland cannot do and some X11 window managers do badly; each would also cost a webview. Settings hides **Show splash screen on startup**, **In-app popup** and **Install updates automatically** there (the startup install runs inside the splash). The background update check and its banner do not depend on the splash.

| Window       | Size    | Properties                                                                                              |
| ------------ | ------- | ------------------------------------------------------------------------------------------------------- |
| main         | 920x560 | Resizable (min 640x440), frameless, initially hidden (shown by window-state restore), dark bg `#0e0e0e` |
| splash       | 320x122 | Frameless, transparent, no shadow, always-on-top, skip taskbar, not focusable, initially hidden (`tauri.conf.json`) |
| copy-popup   | Section 5.6 | Frameless, transparent, no shadow, always-on-top, skip taskbar, not resizable                           |
| paste-popup  | Section 5.6 | Same as copy-popup                                                                                      |
| notification | 320x104 | Same as copy-popup, plus `ignore_cursor_events`, positioned at bottom-right of screen                   |
| link-popup   | 392x300 | Same as copy-popup; shown without taking focus, at the bottom center of the screen, resized to its content       |

### 8.2 Permissions (capabilities/default.json)

Applied to every window:

- `core:default` - basic Tauri runtime
- `core:window:allow-show`, `allow-hide`, `allow-close`, `allow-set-position`, `allow-start-dragging`, `allow-minimize`, `allow-maximize`, `allow-unmaximize`, and the `is-visible`/`is-maximized` queries
- `core:event:allow-listen`, `core:event:allow-unlisten` - listen for custom events
- `global-shortcut:allow-register`, `allow-unregister`, `allow-is-registered` - global keyboard shortcuts
- `autostart:allow-enable`, `allow-disable`, `allow-is-enabled` - run on startup
- `updater:default`, `notification:default` - self-update and OS notifications

### 8.3 Build

- **Dev**: `bun run dev` -> Vite on `localhost:1420`
- **Prod**: `bun run build` -> `tsc && vite build` -> `dist/`
- **Bundle**: `tauri.conf.json` targets `nsis`, `deb`, `rpm`, `app` and `dmg` (macOS 10.15 and later). Which of them a release builds and publishes is in `docs/releasing.md` at the workspace root.
- **Release profile**: `opt-level = "z"`, LTO, single codegen unit, stripped symbols

---

## 9. Cross-System Invariants

These constraints span both this app and the backend. Breaking one breaks correctness, security or the offline-first guarantee.

The **promises** are the workspace root `docs/architecture.md` (Cross-Component Invariants) - that is where they are stated and where a new one is added. What only this file can say is the second column: which function, which file, and what has to be called to keep each one. Rows without a root counterpart (7, 8, 17, 18) are this app's alone.

| #   | Invariant                                      | App-side implication                                                                                                                                                  |
| --- | ---------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **The local store is readable without the network** | `app.db` opens with what is on this PC: plain rows, or rows sealed under the key in this PC's keychain (section 7.1). No account, server or password is ever needed to read it. |
| 2   | **Sync is always optional**                    | App boots and operates fully without `SyncClient` initialized. `sync_client: None` is a valid steady state.                                                           |
| 3   | **Server never sees plaintext**                | `crypto::encrypt` must be called before any data leaves the process. The `client.rs` HTTP methods only accept pre-encrypted `SyncEntry` structs.                      |
| 4   | **UMK never leaves the device**                | The UMK (from `unwrap_umk`) is stored only in `SyncClient`'s memory field. Never written to any file, log, or IPC response. Cleared on `sync_logout()` or app exit.         |
| 5   | **Tombstones always propagate**                | The delete commands go through `forward_deletes`. With a client, `delete_entries` writes every Delete to the outbox before sending, offline included; with sync off, `IdMap::mark_removed_offline` writes a `local_only` marker. No merge or restore sweep may bring back a key that is due in the outbox, in flight, marked, or removed this run. |
| 6   | **Capture pipeline is untouched**              | `clipboard_watcher.rs` and `hotkeys.rs` must not have sync logic. The `on_new_clipboard_entry` call happens after `history.push()`, as a post-commit side-effect.               |
| 7   | **Suppress flag is respected**                 | `SyncClient.on_new_clipboard_entry` must only be called when a genuine new entry is inserted, not on suppress-skipped polls.                                                    |

| 8   | **Sync runtime never blocks the main runtime** | `SyncClient` work runs in its dedicated background Tokio runtime. Entry points such as `on_new_clipboard_entry` are synchronous and spawn onto it through the stored `handle` - never `block_on` from the Tauri runtime. |
| 9   | **Cursor advances only on confirmed merge**    | `POST /sync/cursor` is sent only after the pulled entry is successfully decrypted and inserted into the local store, whose insert writes the row before it returns. |
| 10  | **ID mapping must survive restarts**           | The id map row is written synchronously after each successful push response. A crash between push and write is recoverable - the server deduplicates by `client_id`.   |
| 11  | **Sharing is always opt-in**                   | An entry gets a `group_id` only from an explicit share or an enabled send filter that matched it as it was created here. A filter never overrides a decision already recorded. Send filters default to off, and local labels never share by themselves. |
| 12  | **File/video sync is size-gated**              | `kind: 'file'` entries exceeding 5 MB total must never be pushed. Refuse the outbox row and emit `sync:entry-skipped`; do not silently drop.                                           |
| 13  | **A group key is never lost while entries reference it** | Group keyrings keep every key we have held, newest first, and are recovered from the server-side wrapped keyring on reconnect. A rekey prepends; it never replaces. |
| 14  | **Settings blob is encrypted**                 | `crypto::encrypt(UMK, settings_json)` must be called before `PUT /settings`. Never send plaintext preferences over the network.                                       |
| 15  | **Device-specific settings are never synced**  | `sync_enabled`, `sync_server_url`, `sync_mode`, `group_autocopy:*`, autostart, and window geometry never enter the blob: `sync_settings` keeps only `ROAMING_JSON_KEYS` from `settings.json`, and passes `NO_LONGER_ROAMING` through as the account has them, never applying them. |
| 16  | **Settings push is debounced**                 | `schedule_settings_sync()` resets a 2-second timer. Never call `PUT /settings` directly from a mutation - always go through a round, which pulls before it pushes.  |
| 17  | **Auto-copy cannot flood the clipboard**       | Only WebSocket-delivered group entries may auto-copy - never a pull page, never a personal entry - and the write sets the suppress flag before touching the clipboard. |
| 18  | **Manual mode never loses an entry**           | `last_server_ts` advances only in the pull path. An entry skipped live in manual mode must still arrive on the next Sync now.                                          |

Related: the wire contract is `orange-copy-paste-clipboard-backend/docs/architecture.md`; who may do what is the root `docs/permissions.md`; past regressions and their root causes are in `docs/bugfix-history.md`.
