# RoverTools - Where Everything Lives

**Owns:** the map of the doc set, and the invariants that bind the client and the backend
together so neither doc can own them alone.
**Not here:** anything one component enforces by itself. Wire contract, payloads and DDL are
the backend's; state, commands and runtime behavior are the client's; who-may-do-what is
`permissions.md`. This file links, it does not describe.

One fact, one home. This page is deliberately short: it used to describe the whole system a
third time, and the third copy is what went stale.

---

## 1. The components

| Path | Role | Repo |
|------|------|------|
| `orange-copy-paste-clipboard-app-rust/` | Desktop app. React + TypeScript UI, Tauri v2 + Rust core. Captures the clipboard, stores history and notes locally, holds every key, does all encryption. | Lives **directly** in the parent repo |
| `orange-copy-paste-clipboard-backend/` | Cloud sync API. FastAPI + Supabase Postgres + Redis + S3/R2. Verifies JWTs, stores ciphertext, fans out over WebSocket, brokers blobs. | Its own repo, cloned inside the parent |
| `orange-copy-paste-clipboard-website/` | Public docs + presentation site. Astro + Starlight. End-user how-to and the marketing landing page; not part of the product runtime. | Its own repo, cloned inside the parent |

The client and the backend are the two product halves. The backend is a relay and a
store: it never holds a key that could open anything it persists, which is why it can be
stateless about content and strict about identity. The website is documentation only - it
describes product behavior and links to the homes below, it enforces nothing.

### Names in the app and in code

Each feature has one name, the same in the app, the docs, the code, the routes, the
tables, the events and the saved data:

| Name | What it is | Until app 0.7.1 the code called it |
|---|---|---|
| **Group** | A live feed shared with other people. `group` (`/groups`, `group_id`, `group:rekey`, `GroupsScreen.tsx`). | `space` |
| **Label** | A name and color on your own entries and notes. `label` (`labels`, `sc-labels`, `LabelManagerCard.tsx`). | `group` |
| **Name** | The name an entry can be given. `name` (`entry_set_name`). | `label` |

**The shift, decided 2026-12-24.** Until app 0.7.1 and server 2.3.3 the code kept the old names, so
`groups` meant labels and `space` meant a group. The next app release and server 3.0.0 rename them all
at once, with no copy of the old names left to answer, so an older app cannot reach the
server (`min_app_version`). What carries the old names forward:

- **On the device:** schema step 6 (`src-tauri/src/storage/renames.rs`) renames the columns,
  vault keys, deletion records, notifications and sync state, and the next launch reseals
  every entry and note. `settings.json`, the roaming settings and localStorage move once.
- **On the server:** migration `0026` renames the tables, columns, indexes and constraints.
- **Still old:** the eight signed texts of encryption format 3 (`kdf/space-share` and the
  rest in `FORMAT.md`) say `space`, because they are part of what is signed. They change only
  with format 4. Item details already on the server keep `groups` and `label` until each item
  is sealed again, and the app reads both until then.

## 2. Which doc answers which question

| Question | Doc |
|----------|-----|
| What does the API look like - routes, payloads, DDL, socket events, the crypto envelope? | `orange-copy-paste-clipboard-backend/docs/architecture.md` |
| How does the app work inside - state, Tauri commands, events, persistence, the sync engine? | `orange-copy-paste-clipboard-app-rust/docs/architecture.md` |
| What does the app look like - named colors and sizes, shared controls, settled design choices? | `orange-copy-paste-clipboard-app-rust/docs/design.md` |
| Who may do what to an entry or inside a group, and where is it enforced? | `permissions.md` |
| Has this broken before, and why? | `orange-copy-paste-clipboard-app-rust/docs/bugfix-history.md` |
| How does a release get cut? | `releasing.md` |
| How do I reach, recover, harden, and deploy the self-hosted VPS? | `orange-copy-paste-clipboard-backend/docs/DEPLOY.md` |
| How do I work in this repo? | `CLAUDE.md` at the workspace root |
| Where do end users learn to install and use the app? | `orange-copy-paste-clipboard-website/` - the public docs + marketing site |
| How is a group key handed over / how does join approval work, and why was the design chosen? | website Developers section - `/docs/developers/design/*` (decision records with inline sequence diagrams) |

The backend doc is the source of truth for anything crossing the wire. When it and this
page disagree, the backend doc wins; when the backend doc and the code disagree, the code
wins and the doc is a bug.

## 3. Cross-Component Invariants

These are the reason this file exists. Each one is a promise **neither** component can keep
alone, so it has no home in either doc. Preserve them across any change to either repo.

| # | Invariant |
|---|---|
| 1 | **The local store is readable without the network.** `app.db` is plain by default; with encryption at rest on, its text columns are sealed under a key held in that PC's own keychain, never under the account's keys. Nothing on disk needs the server, the account or a password to open. The sync encryption boundary is the network. |
| 2 | **Sync is always optional.** The app is fully functional with no account, no network and no server. Nothing in the capture, search, paste or notes paths may block on it. |
| 3 | **The server never sees plaintext or any key.** `encrypted_content` and `encrypted_metadata` are sealed on-device before any network call, and `wrapped_keys` / `wrapped_group_keys` stay opaque - the server holds no private key that could open either. |
| 4 | **The UMK never leaves the device in the clear, and neither does the password.** In memory only, unwrapped at login from the password, the address and `kdf_salt`, cleared on lock or exit. The server holds only the wrapped envelope; Supabase holds only a separate login key derived from the password. |
| 5 | **Tombstones always propagate.** The server takes a deletion over any stored version, and a `deleted_at` on a received entry is honoured. One exception, on the client: a note edited here and not yet sent stays, and is sent again. The server forgets a tombstone once every device has seen it. A device away for longer reads the whole account before it sends anything, and drops what is no longer there. |
| 6 | **The capture pipeline is untouched by sync.** The clipboard watcher and the suppress-flag flow are not modified by sync logic. Sync is a post-capture side effect. |
| 7 | **Pins and labels sync both ways.** A pin or label change on one device reaches every other device holding that entry. |
| 8 | **Removing a member rotates the Group Key.** Removal, or a member leaving, asks the owner's client for a new key. The remaining members keep the current one until it arrives. Rotation is best-effort by design - never document or present it as airtight. With signed sharing on, the owner's app signs the new member list and the new key together. |
| 9 | **The cursor advances only on confirmed receipt.** `POST /sync/cursor` is called after entries are decrypted and merged, never before. |
| 10 | **The id mapping survives restarts.** Losing `client_id -> server_id` duplicates every entry on the next push. |
| 11 | **Sharing is always opt-in.** No entry carries a group id unless the user shared it or that group's send filter is on and matches. Nothing enters a group by default. |
| 12 | **File sync is size-gated on both sides.** A `kind: 'file'` entry over 5 MB total is not pushed, and the server refuses it anyway (413 from `request-upload`). |
| 13 | **Leaving a group stops future sharing.** Its id is dropped from the client's share records and its keyring dropped and zeroized, so no later entry is tagged with it. Copies already in members' local stores are unaffected. |
| 14 | **Settings sync is encrypted.** The blob is sealed under the UMK before `PUT /settings`. The server never sees a plaintext preference. |
| 15 | **Device-local settings are never synced.** `sync_enabled`, `sync_server_url`, `sync_mode`, `group_autocopy:*`, autostart and window geometry stay out of the blob. |
| 16 | **Settings sync is debounced.** Batched, at most one push every 2 seconds. Never on a keystroke. |
| 17 | **Content is never encrypted under the UMK or a Group Key.** Every entry gets its own CEK; those keys only wrap it. A push whose envelope carries no `"personal"` wrap is unreadable by its own author. |
| 18 | **Keyrings grow at the front and are never replaced.** A rekey prepends; dropping older keys makes every entry written under them permanently unreadable. |
| 19 | **Tombstones keep their `group_ids`.** A delete must reach the same members the entry did, or their copies never disappear. |
| 20 | **An edit names the version it started from.** The server refuses one made on an older version and returns its own copy; the client merges the two. Neither side drops a change without saying so. |
| 21 | **A trace holds no content.** An action's id, origin, targets, result and timings may be logged and kept. Text, names, emails, keys and raw error text may not. The event catalogue both sides share lists the allowed fields. |
| 22 | **Signed sharing trusts signatures, not the server.** With `v3_enabled` on, an item, share, removal or member list counts only if its signature fits the identity the app remembers for that person. The server checks too, to stop broken objects early, but the app never relies on it. A changed identity gets no keys until the user confirms it. |

## 4. The shape of a change

Anything crossing the wire touches both repos and their docs disagree easily, so the order
matters:

1. **Backend first**, because it is the contract. Route, payload, DDL, socket event - and
   its `docs/architecture.md` in the same commit, since the doc *is* the contract's
   readable form.
2. **Client second**, against what the backend now accepts. Its doc gets a line only if
   client internals changed - not a copy of the payload.
3. **`permissions.md`** only if the change is about who may do something.
4. **This file** only if the change adds an invariant neither component can keep alone.

Migrations are authored freely, but **the deploy never applies them**. It only rebuilds and
restarts the service, so a merged revision has not reached the database until someone
applies it with the backend's Migrate database workflow. Never assume a green deploy
migrated. Commits stay scoped to one repo.
