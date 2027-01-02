//! Sync protocol v3 against a real backend, with whole [`SyncClient`]s: their
//! stores, sockets and outboxes.
//!
//! Behind the `live-tests` feature, because linking a Tauri app into the test
//! program needs a manifest next to it. As for `live_tests`, point it at a local
//! throwaway server only.
//!
//! No user id is set on the network clients, which keeps the OS keychain out of
//! it, and every app has an identifier of its own, so nothing here comes near an
//! installed app's data.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::live_tests::{device, Admin};
use super::supabase::SupabaseAuth;
use super::signed_objects::UserId;
use super::vault::{wire, SavedState, Vault};
use super::*;
use crate::state::app_state::{AppState, UiView};

/// Prints what the apps log, warnings and up.
struct Print;

impl log::Log for Print {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn && m.target().starts_with("sync")
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            println!("    {}", r.args());
        }
    }
    fn flush(&self) {}
}

/// Stands between one device and the server: notes every request, and can lose
/// the answer to a push.
#[derive(Default)]
struct Wire {
    seen: Mutex<Vec<String>>,
    lose_answer: AtomicBool,
}

impl Wire {
    async fn listen(self: Arc<Self>, server: String) -> String {
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", door.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((client, _)) = door.accept().await {
                let up = tokio::net::TcpStream::connect(&server).await.unwrap();
                tokio::spawn(Arc::clone(&self).carry(client, up));
            }
        });
        url
    }

    async fn carry(self: Arc<Self>, client: tokio::net::TcpStream, up: tokio::net::TcpStream) {
        let (mut from_client, mut to_client) = client.into_split();
        let (mut from_server, mut to_server) = up.into_split();
        let lost = Arc::new(AtomicBool::new(false));
        let (wire, losing) = (Arc::clone(&self), Arc::clone(&lost));
        tokio::spawn(async move {
            let mut buf = vec![0; 64 * 1024];
            while let Ok(n @ 1..) = from_client.read(&mut buf).await {
                let line = String::from_utf8_lossy(&buf[..n.min(200)]).lines().next().unwrap_or_default().to_string();
                if line.ends_with("HTTP/1.1") {
                    if line.starts_with("POST /api/v1/sync/push") && wire.lose_answer.load(Ordering::SeqCst) {
                        losing.store(true, Ordering::SeqCst);
                    }
                    wire.seen.lock().push(line);
                }
                if to_server.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
        });
        let mut buf = vec![0; 64 * 1024];
        while let Ok(n @ 1..) = from_server.read(&mut buf).await {
            if lost.load(Ordering::SeqCst) || to_client.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    }

    fn blob_requests(&self) -> usize {
        self.seen.lock().iter().filter(|l| l.contains("/blobs/")).count()
    }
}

struct Dev {
    name: &'static str,
    app: tauri::App,
    http: Arc<SyncHttpClient>,
    wire: Arc<Wire>,
    umk: [u8; 32],
    user: SyncUser,
}

impl Dev {
    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    fn sync(&self) -> Arc<SyncClient> {
        self.state().sync_client.lock().clone().unwrap()
    }

    fn signed(&self) -> Arc<SignedSync> {
        self.sync().signed().unwrap()
    }

    /// Start the sync engine on what is saved, as a launch does.
    fn launch(&self, rt: &tokio::runtime::Runtime) {
        let old = self.state().sync_client.lock().take();
        if let Some(old) = old {
            old.stop_ws_listener();
        }
        let config = SyncConfig { enabled: true, server_url: self.http.base_url.clone(), ..SyncConfig::default() };
        let sync = Arc::new(SyncClient::new(self.app.handle().clone(), config).unwrap());
        *self.state().sync_client.lock() = Some(Arc::clone(&sync));
        sync.install_hooks(&self.http);
        rt.block_on(sync.start_signed_sync(&self.http, &self.umk, &self.user.user_id)).unwrap();
        assert_eq!(sync.halted(), None, "{}", self.name);
        *sync.umk.lock() = Some(Zeroizing::new(self.umk));
        *sync.http.lock() = Some(Arc::clone(&self.http));
        *sync.user.lock() = Some(self.user.clone());
    }

    fn online(&self, rt: &tokio::runtime::Runtime) {
        self.sync().start_ws_listener();
        until(&format!("{} connects", self.name), || self.sync().status.lock().connected);
        rt.block_on(async {
            self.sync().reconcile_groups().await;
            self.sync().flush_and_pull().await.unwrap();
        });
    }

    fn offline(&self) {
        self.sync().stop_ws_listener();
        self.sync().set_connected(false);
    }

    fn write(&self, text: &str, groups: &[&str]) -> String {
        let note = Note { title: "List".into(), content: text.into(), ..Note::new() };
        let key = format!("note:{}", note.id);
        self.state().notes.lock().upsert_synced(note.clone());
        match groups {
            [] => self.sync().on_new_note(note),
            _ => self.sync().choose_shares(&key, &groups.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
        }
        key
    }

    fn edit(&self, key: &str, text: &str) {
        let id = key.split_once(':').unwrap().1;
        let mut note = self.state().notes.lock().find(id).unwrap().clone();
        note.content = text.into();
        note.updated_at = now_ms().max(note.updated_at + 1);
        self.state().notes.lock().upsert_synced(note.clone());
        self.sync().on_update_note(note);
    }

    fn text(&self, key: &str) -> Option<String> {
        self.state().notes.lock().find(key.split_once(':').unwrap().1).map(|n| n.content.clone())
    }

    fn image(&self, bytes: &[u8], groups: &[&str]) -> String {
        let entry = ClipboardEntry {
            id: uuid::Uuid::new_v4().to_string(),
            kind: EntryKind::Image,
            content: format!("data:image/png;base64,{}", B64.encode(bytes)),
            timestamp: now_ms(),
            pinned: false,
            labels: Vec::new(),
            name: None,
            encrypted: false,
            content_hash: None,
        };
        let key = format!("clipboard:{}", entry.id);
        assert!(self.state().history.lock().upsert_synced(entry));
        self.sync().choose_shares(&key, &groups.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        key
    }

    fn picture(&self, key: &str) -> Option<Vec<u8>> {
        let content = self.state().history.lock().find(key.split_once(':').unwrap().1)?.content.clone();
        read_image_bytes(&content).ok().map(|(bytes, _)| bytes)
    }

    fn sent(&self, key: &str) -> bool {
        !self.sync().outbox.lock().contains(key)
    }

    /// Who the placeholder for `key` in `group` says wrote it and removed it.
    fn marker(&self, key: &str, group: &str) -> Option<(Option<String>, Option<String>, bool)> {
        let m = self.sync().id_map.lock().deleted_marker(key).filter(|m| m.names(group))?;
        Some((m.owner_id, m.removed_by, m.by_author))
    }

    fn close(self) {
        self.offline();
        let sync = self.state().sync_client.lock().take();
        drop(sync);
        if let Ok(dir) = self.app.path().app_data_dir() {
            assert!(dir.to_string_lossy().contains("ocp-live-test-"));
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("never happened: {what}");
}

/// A new app with nothing in it, signed in to `email`.
fn dev(rt: &tokio::runtime::Runtime, server: &str, auth: &Arc<SupabaseAuth>, name: &'static str, n: u8, email: &str, umk: [u8; 32]) -> Dev {
    let mut context = crate::context();
    context.config_mut().identifier = format!("ocp-live-test-{}-{n}", std::process::id());
    let app = tauri::Builder::default().any_thread().build(context).unwrap();
    let db = Db::open_in_memory();
    let on = |v| Arc::new(AtomicBool::new(v));
    app.manage(AppState {
        db: std::sync::OnceLock::from(Arc::clone(&db)),
        history: Default::default(),
        suppress_next_capture: Default::default(),
        keep_history: on(true),
        close_to_tray: on(false),
        os_notifications: on(false),
        start_minimized: on(false),
        notification_enabled: on(false),
        notif_copy: on(false),
        notif_paste: on(false),
        autosave: on(false),
        move_repeats: on(true),
        show_splash: on(false),
        splash_updating: on(false),
        active_clipboard_ids: Default::default(),
        notes: Default::default(),
        notifications: Default::default(),
        reminders: Default::default(),
        link_reminders: on(false),
        link_popup: Default::default(),
        sync_client: Mutex::new(None),
        ui_view: Arc::new(Mutex::new(UiView::default())),
    });
    app.state::<AppState>().history.lock().attach_db(Arc::clone(&db));
    app.state::<AppState>().notes.lock().attach_db(db);

    let wire = Arc::new(Wire::default());
    let (http, user) = rt.block_on(async {
        let url = Arc::clone(&wire).listen(server.trim_start_matches("http://").to_string()).await;
        let http = device(&url, auth, email, name).await;
        let user_id = http.bootstrap(None).await.unwrap().user_id;
        http.set_umk_proof(&umk);
        (http, SyncUser { user_id, email: email.into(), display_name: name.into(), avatar_url: None })
    });
    Dev { name, app, http, wire, umk, user }
}

/// Put a new account on v3. Moving one that has items is another matter.
async fn start_account(d: &Dev) {
    let me = UserId(wire::from_uuid(&d.user.user_id).unwrap());
    let vault = Vault::open(&d.umk, me, &SavedState::default()).unwrap();
    d.http.send_route(reqwest::Method::PUT, "/api/v1/account/keys/bundle", &vault.bundle()).await.unwrap();
    d.http.send_route(reqwest::Method::PUT, "/api/v1/account/keys/marker", &vault.marker(now_ms()).unwrap()).await.unwrap();
}

async fn new_group(owner: &Dev, name: &str) -> (String, String) {
    let made = owner
        .http
        .create_group(client::CreateGroupRequest { name: name.into(), share_history: true })
        .await
        .unwrap();
    owner.signed().first_settings(&made.group_id, false, true);
    owner.sync().reconcile_groups().await;
    assert!(owner.sync().has_group_key(&made.group_id));
    (made.group_id, made.invite_code)
}

async fn invite(owner: &Dev, group: &str, who: &Dev) {
    let invite = owner.http.send_group_invite(group, &who.user.email).await.unwrap();
    if owner.sync().signed().is_some() {
        assert_eq!(invite.invitee_user_id.as_deref(), Some(who.user.user_id.as_str()));
    }
    owner.sync().attach_invite_key(&invite).await;
    who.http.accept_invite(&invite.id).await.unwrap();
}

/// The throwaway server and what every test needs to talk to it.
struct World {
    base: String,
    rt: tokio::runtime::Runtime,
    admin: Admin,
    auth: Arc<SupabaseAuth>,
}

impl World {
    fn start() -> Self {
        let base = std::env::var("OCP_LIVE_URL").expect("OCP_LIVE_URL");
        assert!(base.starts_with("http://127.0.0.1:"), "a local throwaway server only");
        let key = std::env::var("OCP_LIVE_ADMIN_KEY").expect("OCP_LIVE_ADMIN_KEY");
        super::tls::install_default_provider();
        let _ = log::set_logger(&Print).map(|()| log::set_max_level(log::LevelFilter::Warn));
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let admin = Admin { base: base.clone(), key, http: reqwest::Client::new() };
        let found: serde_json::Value = rt.block_on(async {
            let url = format!("{base}{}", super::developer::DISCOVERY_PATH);
            admin.http.get(url).send().await.unwrap().json().await.unwrap()
        });
        let auth = Arc::new(SupabaseAuth::new(
            found["supabase_url"].as_str().unwrap(),
            found["supabase_anon_key"].as_str().unwrap(),
        ));
        Self { base, rt, admin, auth }
    }

    fn set(&self, name: &str, value: serde_json::Value) {
        let (path, body) = (format!("/settings/{name}"), json!({ "value": value, "reason": "live test" }));
        self.rt.block_on(self.admin.call(reqwest::Method::PUT, &path, body));
    }

    /// The limits of the plan every account has.
    fn storage(&self, limits: serde_json::Value) {
        let body = json!({ "name": "Free", "limits": limits, "reason": "live test" });
        self.rt.block_on(self.admin.call(reqwest::Method::PUT, "/plans/free", body));
    }

    fn account(&self, who: &str) -> String {
        let email = format!("{who}-{}@example.com", uuid::Uuid::new_v4());
        self.rt.block_on(self.auth.sign_up(&email, "a test password")).unwrap();
        email
    }
}

#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_signed_sync_three_accounts() {
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    let step = |what: &str| println!("ok: {what}");
    let set = |name: &str, value: serde_json::Value| world.set(name, value);
    set("v3_enabled", json!(true));
    let account = |who: &str| world.account(who);
    let (owners, authors, members) = (account("owner"), account("author"), account("member"));
    let owner = dev(rt, base, auth, "owner", 0, &owners, [1; 32]);
    let author = dev(rt, base, auth, "author", 1, &authors, [2; 32]);
    let member = dev(rt, base, auth, "member", 2, &members, [3; 32]);
    let second = dev(rt, base, auth, "author's second", 3, &authors, [2; 32]);
    for d in [&owner, &author, &member] {
        rt.block_on(start_account(d));
    }
    for d in [&owner, &author, &member, &second] {
        d.launch(rt);
        d.online(rt);
    }
    let id = |d: &Dev| Some(d.user.user_id.clone());
    step("three accounts and four devices on v3");

    // Joining, by invite and by request.
    let (one, code) = rt.block_on(new_group(&owner, "One"));
    let (two, _) = rt.block_on(new_group(&owner, "Two"));
    rt.block_on(async {
        invite(&owner, &one, &author).await;
        invite(&owner, &two, &author).await;
        invite(&owner, &two, &member).await;
        member.http.join_group(client::JoinGroupRequest { invite_code: code }).await.unwrap();
        let asked = owner.http.list_join_requests(&one).await.unwrap();
        owner.sync().approve_join_request(&one, &asked[0].id).await.unwrap();
    });
    for d in [&author, &member, &second] {
        for group in [&one, &two] {
            until(&format!("{} can use the group", d.name), || d.sync().has_group_key(group));
        }
    }
    step("joined by invite and by request, with the key");

    // An item shared and opened, then taken down by the owner while all watch.
    let first = author.write("to be taken down", &[&one]);
    for d in [&owner, &member, &second] {
        until(&format!("{} has the note", d.name), || d.text(&first).is_some());
    }
    assert_eq!(member.sync().id_map.lock().owner_of(&first), id(&author));
    let take_down = |key: &str, group: &str| {
        let item = key.split_once(':').unwrap().1;
        rt.block_on(owner.sync().remove_group_entry(group, item, "note")).unwrap();
    };
    take_down(&first, &one);
    until("the member's copy goes", || member.text(&first).is_none());
    until("the author is told", || author.marker(&first, &one).is_some());
    let by_owner = (id(&author), id(&owner), false);
    assert_eq!(owner.marker(&first, &one), Some(by_owner.clone()));
    assert_eq!(member.marker(&first, &one), Some(by_owner.clone()));
    // No name on one's own: the placeholder says "You".
    assert_eq!(author.marker(&first, &one), Some((None, id(&owner), false)));
    assert_eq!(author.text(&first).as_deref(), Some("to be taken down"), "the author keeps it");
    assert!(owner.text(&first).is_none());
    step("a removal by the owner, live: everyone's marker names the author and the owner");

    // The same, for somebody who was away.
    let away = author.write("taken down while away", &[&one]);
    until("the member has it", || member.text(&away).is_some());
    member.offline();
    until("the owner has it", || owner.text(&away).is_some());
    take_down(&away, &one);
    assert!(member.text(&away).is_some());
    member.online(rt);
    assert!(member.text(&away).is_none());
    assert_eq!(member.marker(&away, &one), Some(by_owner.clone()));
    step("the same for a member who was offline");

    // In two groups, taken out of one.
    let both = author.write("in two groups", &[&one, &two]);
    until("the member has it", || member.text(&both).is_some());
    until("the owner has it", || owner.text(&both).is_some());
    take_down(&both, &one);
    until("the member's marker", || member.marker(&both, &one).is_some());
    assert_eq!(member.marker(&both, &one), Some(by_owner.clone()));
    assert_eq!(member.marker(&both, &two), None);
    assert!(member.text(&both).is_some() && owner.text(&both).is_some());
    assert_eq!(member.sync().id_map.lock().shared_in(&both), vec![two.clone()]);
    until("the author is told", || author.marker(&both, &one).is_some());
    author.edit(&both, "still in the second");
    until("the edit arrives", || member.text(&both).as_deref() == Some("still in the second"));
    assert_eq!(member.sync().id_map.lock().shared_in(&both), vec![two.clone()], "an edit does not put it back");
    step("an item in two groups, removed from one");

    // The author takes one back.
    let back = author.write("taken back", &[&one]);
    until("the member has it", || member.text(&back).is_some());
    let item = back.split_once(':').unwrap().1;
    rt.block_on(author.sync().remove_group_entry(&one, item, "note")).unwrap();
    until("the member's copy goes", || member.text(&back).is_none());
    assert_eq!(member.marker(&back, &one), Some((id(&author), id(&author), true)));
    step("the author's own removal is shown as theirs");

    // Comments.
    let item = both.split_once(':').unwrap().1;
    let said = rt.block_on(member.sync().add_group_comment(&two, item, "note", "a comment")).unwrap();
    assert!(said.is_mine);
    let thread = rt.block_on(author.sync().list_group_comments(&two, item, "note")).unwrap();
    assert_eq!((thread.len(), thread[0].body.as_str(), Some(thread[0].author_id.clone())), (1, "a comment", id(&member)));
    step("a comment, read by the item's author");

    // Images.
    let small: Vec<u8> = (0..signed_sync::INLINE_IMAGE_BYTES).map(|i| (i % 251) as u8).collect();
    let picture = author.image(&small, &[&one]);
    until("the small image arrives", || member.picture(&picture).is_some());
    assert!(member.picture(&picture).unwrap() == small);
    let item = picture.split_once(':').unwrap().1;
    let entry = {
        let state = author.state();
        let mut history = state.history.lock();
        let entry = ClipboardEntry { pinned: true, ..history.find(item).unwrap().clone() };
        history.upsert_synced(entry.clone());
        entry
    };
    author.sync().on_update_clipboard_entry(entry);
    until("the pin arrives on the second device", || {
        second.state().history.lock().find(item).is_some_and(|e| e.pinned)
    });
    assert_eq!([&author, &member, &second].map(|d| d.wire.blob_requests()), [0, 0, 0]);
    step("an image at the limit, shared and pinned without a blob request");
    let large: Vec<u8> = small.iter().copied().chain([1]).collect();
    let picture = author.image(&large, &[&one]);
    until("the large image arrives", || member.picture(&picture).is_some());
    assert!(member.picture(&picture).unwrap() == large);
    assert!(author.wire.blob_requests() > 0 && member.wire.blob_requests() > 0);
    step("an image one byte over it, uploaded and opened");

    // A note changed on two devices from the same version.
    let shared = author.write("as it was", &[]);
    until("the second device has it", || second.text(&shared).is_some());
    second.offline();
    author.edit(&shared, "from the first");
    until("the first edit is sent", || author.sent(&shared));
    second.edit(&shared, "from the second");
    until("the second edit is settled", || second.sent(&shared));
    second.online(rt);
    let texts = |d: &Dev| {
        let state = d.state();
        let notes = state.notes.lock();
        let mut texts: Vec<_> = notes.all().iter().map(|n| n.content.clone()).filter(|c| c.starts_with("from the ")).collect();
        texts.sort();
        texts
    };
    for d in [&author, &second] {
        until(&format!("{} has both texts", d.name), || texts(d) == ["from the first", "from the second"]);
    }
    assert_eq!(author.text(&shared), second.text(&shared));
    step("a note edited on two devices keeps both texts");

    // Settings.
    rt.block_on(async {
        assert_eq!(author.signed().pull_settings().await.unwrap(), None);
        assert!(author.signed().push_settings(r#"{"theme":"dark"}"#).await.unwrap());
        assert!(!second.signed().push_settings("{}").await.unwrap(), "not over settings it has not seen");
        assert_eq!(second.signed().pull_settings().await.unwrap().as_deref(), Some(r#"{"theme":"dark"}"#));
        assert!(second.signed().push_settings(r#"{"theme":"light"}"#).await.unwrap());
    });
    step("encrypted settings");

    // The answer to a push is lost, and the app restarts.
    author.offline();
    author.wire.lose_answer.store(true, Ordering::SeqCst);
    let torn = author.write("sealed", &[&two]);
    until("it is sealed", || author.sync().outbox.lock().sealed(&torn).is_some());
    until("the server has it", || member.text(&torn).as_deref() == Some("sealed"));
    until("the push gives up", || !author.sync().in_flight.lock().contains(&torn));
    assert!(!author.sent(&torn));
    author.edit(&torn, "changed before the restart");
    until("the push gives up again", || !author.sync().in_flight.lock().contains(&torn));
    author.launch(rt);
    assert!(author.sync().outbox.lock().sealed(&torn).is_some(), "it survived the restart");
    // Its own push comes back in a pull before the answer does.
    let notes = author.state().notes.lock().all().len();
    let page = rt.block_on(author.http.pull_entries(None, 500)).unwrap();
    let row = page.entries.iter().find(|e| torn.ends_with(&e.client_id)).unwrap();
    author.sync().merge_pulled(std::slice::from_ref(row), MergeSource::Pull);
    assert_eq!(author.text(&torn).as_deref(), Some("changed before the restart"));
    assert_eq!(author.state().notes.lock().all().len(), notes, "no second copy");
    assert!(author.sync().outbox.lock().sealed(&torn).is_none(), "taken as the answer");
    assert!(author.sync().outbox.lock().contains(&torn), "the later change is still due");
    author.wire.lose_answer.store(false, Ordering::SeqCst);
    author.online(rt);
    until("it is settled", || author.sent(&torn));
    until("the later change arrives", || member.text(&torn).as_deref() == Some("changed before the restart"));
    assert_eq!(author.text(&torn).as_deref(), Some("changed before the restart"));
    assert!(author.sync().outbox.lock().refused().is_empty());
    step("a restart between sealing and the answer");

    // A deletion by the author.
    let gone = author.write("deleted later", &[&two]);
    until("the member has it", || member.text(&gone).is_some());
    let item = gone.split_once(':').unwrap().1.to_string();
    author.state().notes.lock().delete(&item);
    author.sync().delete_entries(EntryType::Notes, vec![(item, None)]);
    until("the member's copy goes", || member.text(&gone).is_none());
    assert_eq!(member.marker(&gone, &two), Some((id(&author), id(&author), true)));
    step("a deletion by the author");

    // Removed from a group, and what is shared there afterwards.
    rt.block_on(async {
        owner.http.remove_group_member(&one, &member.user.user_id).await.unwrap();
        owner.signed().disallow(&one, &member.user.user_id);
        owner.sync().reconcile_groups().await;
        author.sync().reconcile_groups().await;
    });
    let private = author.write("after they left", &[&one]);
    until("the owner has it", || owner.text(&private).is_some());
    member.offline();
    member.online(rt);
    assert_eq!(member.text(&private), None);
    // Handed the row by a server that does not keep to the rules.
    let page = rt.block_on(owner.http.pull_entries(None, 500)).unwrap();
    let row = page.entries.iter().find(|e| private.ends_with(&e.client_id)).unwrap();
    member.sync().merge_pulled(std::slice::from_ref(row), MergeSource::Pull);
    assert_eq!(member.text(&private), None);
    assert!(member.sync().has_group_key(&two), "the other group goes on");
    step("a removed member cannot read what is shared afterwards");

    // An app the server no longer serves.
    set("min_app_version", json!("99.0.0"));
    until("the server says so", || {
        let _ = rt.block_on(author.http.account());
        author.sync().status.lock().stopped.is_some()
    });
    assert_eq!(author.sync().halted().as_deref(), Some(client::TOO_OLD_MESSAGE));
    let refused = rt.block_on(author.sync().flush_and_pull()).unwrap_err();
    assert_eq!(refused, client::TOO_OLD_MESSAGE);
    set("min_app_version", serde_json::Value::Null);
    step("an app that is too old stops with a message");

    set("v3_enabled", serde_json::Value::Null);
    for d in [owner, author, member, second] {
        d.close();
    }
}

/// The account's own rows on the server: id, format, and whether it is deleted.
fn rows(rt: &tokio::runtime::Runtime, d: &Dev) -> HashMap<String, (u32, bool)> {
    d.http.reads_signed.store(true, Ordering::Relaxed);
    let page = rt.block_on(d.http.pull_entries(None, 500)).unwrap();
    let own = page.entries.into_iter().filter(|e| e.user_id.as_deref() == Some(d.user.user_id.as_str()));
    own.map(|e| (e.client_id, (e.format.unwrap_or(2), e.deleted_at.is_some()))).collect()
}

/// The same, after what the app's timer does: a pull, which also tries again to
/// move what did not fit. The server counts an upload nobody finished for a while.
fn rows_after_pull(rt: &tokio::runtime::Runtime, d: &Dev) -> HashMap<String, (u32, bool)> {
    let _ = rt.block_on(d.sync().flush_and_pull());
    rows(rt, d)
}

/// Three accounts with items from before format 3. The author is in two groups
/// whose owners update later, and has two devices that move the account at once.
#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_account_move() {
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    let step = |what: &str| println!("ok: {what}");
    world.set("v3_enabled", serde_json::Value::Null);
    let (owners, authors, others) = (world.account("owner"), world.account("author"), world.account("other"));
    let owner = dev(rt, base, auth, "owner", 10, &owners, [1; 32]);
    let author = dev(rt, base, auth, "author", 11, &authors, [2; 32]);
    let other = dev(rt, base, auth, "other", 12, &others, [3; 32]);
    let second = dev(rt, base, auth, "author's second", 13, &authors, [2; 32]);
    let id_of = |key: &str| key.split_once(':').unwrap().1.to_string();
    for d in [&owner, &author, &other, &second] {
        let public = B64.encode(crypto::derive_identity_keypair(&d.umk).1);
        let keys = client::RegisterKeysRequest { identity_pubkey: public, device_pubkey: B64.encode(*crypto::random_key()) };
        rt.block_on(d.http.register_keys(keys)).unwrap();
        d.launch(rt);
        assert!(d.sync().signed().is_none());
        d.online(rt);
    }

    // Everything here is written in format 2.
    let group = |d: &Dev, name: &str| {
        let made = rt.block_on(d.http.create_group(client::CreateGroupRequest { name: name.into(), share_history: true })).unwrap();
        rt.block_on(d.sync().reconcile_groups());
        made.group_id
    };
    let (one, two) = (group(&owner, "One"), group(&other, "Two"));
    rt.block_on(async {
        invite(&owner, &one, &author).await;
        invite(&other, &two, &author).await;
        author.sync().reconcile_groups().await;
        second.sync().reconcile_groups().await;
    });
    for s in [&one, &two] {
        until("the author has the group key", || author.sync().has_group_key(s));
    }
    let private = author.write("private", &[]);
    let in_one = author.write("in one", &[&one]);
    let in_both = author.write("in both", &[&one, &two]);
    let gone = author.write("deleted before", &[&one]);
    let mine_only = author.write("only on the server", &[]);
    let small = author.image(&[7; 900], &[&one]);
    let bytes: Vec<u8> = (0..90_000u32).map(|i| (i % 253) as u8).collect();
    let large = author.image(&bytes, &[&one]);
    let answer = owner.write("by the owner", &[&one]);
    // Together most of the storage there is, set below: two more fit beside them,
    // since stopping the app halfway can leave one upload that nothing uses.
    let full: Vec<String> = (0..4u32)
        .map(|n| author.image(&(0..180_000u32).map(|i| (i % 241 + n) as u8).collect::<Vec<_>>(), &[]))
        .collect();
    until("the first items are there", || {
        [&in_one, &in_both, &gone].iter().all(|k| owner.text(k).is_some())
            && other.text(&in_both).is_some()
            && [&private, &mine_only, &answer].iter().all(|k| second.text(k).is_some())
            && [&small, &large].iter().all(|k| owner.picture(k).is_some())
            && full.iter().all(|k| second.picture(k).is_some())
    });
    author.state().notes.lock().delete(&id_of(&gone));
    author.sync().delete_entries(EntryType::Notes, vec![(id_of(&gone), None)]);
    until("the deletion arrives", || owner.text(&gone).is_none() && second.text(&gone).is_none());
    assert!(rows(rt, &author).values().all(|(format, _)| *format == 2));
    author.http.reads_signed.store(false, Ordering::Relaxed);
    step("three accounts with old items");

    // The author's app updates first. What is in a group has to wait.
    for d in [&owner, &author, &other, &second] {
        d.offline();
    }
    for d in [&author, &second] {
        d.state().notes.lock().delete(&id_of(&mine_only)); // lost, not deleted
    }
    world.storage(json!({ "default_blob_quota_bytes": 1200 * 1024 }));
    world.set("v3_enabled", json!(true));
    author.wire.lose_answer.store(true, Ordering::SeqCst);
    author.launch(rt);
    author.online(rt);
    until("the private items move", || rows(rt, &author)[&id_of(&private)].0 == 3);
    author.offline();
    author.wire.lose_answer.store(false, Ordering::SeqCst);
    for d in [&author, &second] {
        d.launch(rt);
        d.online(rt);
    }
    until("the rest of them move", || {
        let rows = rows(rt, &author);
        [&private, &mine_only, &gone].iter().all(|k| rows[&id_of(k)].0 == 3)
    });
    until("the pictures of a nearly full account move", || {
        let rows = rows_after_pull(rt, &author);
        full.iter().all(|k| rows[&id_of(k)].0 == 3)
    });
    let now = rows(rt, &author);
    assert!([&in_one, &in_both, &small, &large].iter().all(|k| now[&id_of(k)].0 == 2), "{now:?}");
    assert!(!author.signed().has_moved());
    step("private items move, with lost answers and a restart");

    // Until then the group goes on the old way.
    assert!(author.sync().has_group_key(&one));
    let meanwhile = author.write("written meanwhile", &[&one]);
    until("it is sent", || author.sent(&meanwhile));
    author.edit(&private, "private, edited");
    until("the edit is sent", || author.sent(&private));
    let now = rows(rt, &author);
    assert_eq!((now[&id_of(&meanwhile)].0, now[&id_of(&private)].0), (2, 3));
    until("the second device has the edit", || second.text(&private).as_deref() == Some("private, edited"));
    step("a group whose owner has not updated still works");

    // One owner updates, then the other.
    owner.launch(rt);
    owner.online(rt);
    until("the items in One move", || {
        let rows = rows_after_pull(rt, &author);
        [&in_one, &meanwhile, &small, &large].iter().all(|k| rows[&id_of(k)].0 == 3)
    });
    assert_eq!(rows(rt, &author)[&id_of(&in_both)].0, 2, "Two has not updated");
    until("the owner's account has moved", || owner.signed().has_moved());
    assert!(!author.signed().has_moved());
    other.launch(rt);
    other.online(rt);
    for d in [&author, &second, &other] {
        until(&format!("{} has moved", d.name), || {
            // A pull is what goes on with it, as the app's timer does.
            let _ = rt.block_on(d.sync().flush_and_pull());
            d.signed().has_moved()
        });
    }
    let now = rows(rt, &author);
    assert!(now.values().all(|(format, _)| *format == 3), "{now:?}");
    assert!(now[&id_of(&gone)].1, "still deleted");
    step("everything moves once both owners have updated");

    // Nothing changed for anybody, and a new device reads all of it.
    let fresh = dev(rt, base, auth, "author's new one", 14, &authors, [2; 32]);
    fresh.launch(rt);
    fresh.online(rt);
    assert!(fresh.signed().has_moved());
    for d in [&author, &second, &fresh] {
        let want = [(&private, "private, edited"), (&in_one, "in one"), (&in_both, "in both"), (&mine_only, "only on the server"),
            (&meanwhile, "written meanwhile"), (&answer, "by the owner")];
        for (key, text) in want {
            until(&format!("{} has {text}", d.name), || d.text(key).as_deref() == Some(text));
        }
        until(&format!("{} has the small picture", d.name), || d.picture(&small).as_deref() == Some(&[7; 900]));
        until(&format!("{} has the large picture", d.name), || {
            d.picture(&large).as_deref() == Some(&bytes)
        });
        assert_eq!(d.text(&gone), None, "{}", d.name);
        assert_eq!(d.state().notes.lock().all().len(), 6, "{}: no copies", d.name);
    }
    until("the owner has what came later", || owner.text(&meanwhile).as_deref() == Some("written meanwhile"));
    assert_eq!((owner.text(&in_both), other.text(&in_both)), (Some("in both".into()), Some("in both".into())));
    assert_eq!((other.text(&in_one), other.text(&private)), (None, None));
    let last = author.write("after the move", &[&one, &two]);
    until("both owners get a new item", || [&owner, &other].iter().all(|d| d.text(&last).is_some()));
    step("nothing was lost or doubled");

    world.storage(json!({}));
    world.set("v3_enabled", serde_json::Value::Null);
    for d in [owner, author, other, second, fresh] {
        d.close();
    }
}

/// Two people compare codes. Then one starts their account over, which the
/// other has to be told, and has to confirm before new keys go there.
#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_security_codes() {
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    let step = |what: &str| println!("ok: {what}");
    world.set("v3_enabled", json!(true));
    let (owners, members) = (world.account("owner"), world.account("resets"));
    let owner = dev(rt, base, auth, "owner", 20, &owners, [1; 32]);
    let member = dev(rt, base, auth, "member", 21, &members, [3; 32]);
    for d in [&owner, &member] {
        rt.block_on(start_account(d));
        d.launch(rt);
        d.online(rt);
    }
    let (group, _) = rt.block_on(new_group(&owner, "One"));
    rt.block_on(invite(&owner, &group, &member));
    until("the member can use the group", || member.sync().has_group_key(&group));
    let look = |d: &Dev, other: &Dev| d.sync().person_security(&other.user.user_id);
    let shown = |d: &Dev, other: &Dev| {
        let groups = rt.block_on(d.sync().reconcile_groups());
        groups[0].members.iter().find(|m| m.user_id == other.user.user_id).unwrap().security
    };
    let warned = |d: &Dev| {
        let all = d.state().notifications.lock().all().to_vec();
        all.iter().filter(|n| n.id.starts_with("security-code:")).count()
    };

    until("the owner knows the member", || shown(&owner, &member) == Some(Security::Unverified));
    until("the member knows the owner", || shown(&member, &owner) == Some(Security::Unverified));
    assert_eq!(shown(&owner, &owner), None, "nothing to compare with oneself");
    let code = look(&owner, &member).unwrap().code.unwrap();
    assert_eq!(look(&member, &owner).unwrap().code.as_ref(), Some(&code));
    let confirm = |code: &str| rt.block_on(owner.sync().confirm_person(&member.user.user_id, code));
    assert!(confirm("12345").is_err());
    assert_eq!(confirm(&code).unwrap().state, Security::Verified);
    owner.launch(rt);
    owner.online(rt);
    assert_eq!(shown(&owner, &member), Some(Security::Verified), "kept over a restart");
    assert_eq!(warned(&owner), 0);
    step("both see one code, and comparing it is remembered");

    // The member lost the password and the recovery code.
    member.offline();
    let mut again = dev(rt, base, auth, "member again", 22, &members, [4; 32]);
    again.umk = [4; 32];
    rt.block_on(async {
        let salt = B64.decode(again.http.bootstrap(None).await.unwrap().kdf_salt).unwrap();
        let wrapped = crypto::wrap_umk(&crypto::derive_kek(&[9; 32], &salt), &[4; 32]).unwrap();
        again.http.set_wrapped_umk(wrapped, true).await.unwrap();
        start_account(&again).await;
    });
    again.launch(rt);
    again.online(rt);
    owner.launch(rt);
    owner.online(rt);
    until("the owner sees another code", || shown(&owner, &member) == Some(Security::Changed));
    assert_eq!(warned(&owner), 1, "told once");
    assert!(confirm(&code).is_err(), "the old code confirms nothing");
    std::thread::sleep(Duration::from_secs(1));
    let _ = rt.block_on(again.sync().reconcile_groups());
    assert!(!again.sync().has_group_key(&group), "no key before the owner agrees");
    let new = look(&owner, &member).unwrap().code.unwrap();
    assert_ne!(new, code);
    assert_eq!(confirm(&new).unwrap().state, Security::Verified);
    until("the key goes to the new identity", || {
        let _ = rt.block_on(owner.sync().reconcile_groups());
        let _ = rt.block_on(again.sync().reconcile_groups());
        again.sync().has_group_key(&group)
    });
    let note = owner.write("after the reset", &[&group]);
    until("they can read again", || again.text(&note).is_some());
    assert_eq!(warned(&owner), 1);
    step("a changed identity is refused until it is confirmed");

    world.set("v3_enabled", serde_json::Value::Null);
    for d in [owner, member, again] {
        d.close();
    }
}

/// A device returns after the server has forgotten the deletions it missed.
///
/// Uses `POST /local/away/{device}`, which only the local test server has: it
/// makes the device look silent for a year and prunes the tombstones.
fn long_absence(signed: bool) {
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    let step = |what: &str| println!("ok: {what}");
    world.set("v3_enabled", if signed { json!(true) } else { serde_json::Value::Null });
    let mine = world.account("author");
    let n = if signed { 30 } else { 40 };
    let here = dev(rt, base, auth, "here", n, &mine, [2; 32]);
    let away = dev(rt, base, auth, "away", n + 1, &mine, [2; 32]);
    if signed {
        rt.block_on(start_account(&here));
    }
    for d in [&here, &away] {
        d.launch(rt);
        assert_eq!(d.sync().signed().is_some(), signed);
        d.online(rt);
    }
    let id_of = |key: &str| key.split_once(':').unwrap().1.to_string();
    let [kept, gone, pinned, edited, late] = ["kept", "gone", "pinned", "edited", "changed here"].map(|t| here.write(t, &[]));
    let all = [&kept, &gone, &pinned, &edited, &late];
    until("both have the notes", || all.iter().all(|k| away.text(k).is_some() && here.sent(k)));
    rt.block_on(away.sync().flush_and_pull()).unwrap();
    away.offline();

    // Work that never left, one change of the text and one that is only a pin.
    away.sync().quitting.store(true, Ordering::SeqCst);
    away.edit(&edited, "edited while away");
    let pin = |d: &Dev, key: &str| {
        let mut note = d.state().notes.lock().find(&id_of(key)).unwrap().clone();
        note.pinned = true;
        note.updated_at = now_ms().max(note.updated_at + 1);
        d.state().notes.lock().upsert_synced(note.clone());
        d.sync().on_update_note(note);
    };
    pin(&away, &pinned);
    let new = away.write("written while away", &[]);
    assert!([&edited, &pinned, &new].iter().all(|k| !away.sent(k)));

    for key in [&gone, &pinned, &edited] {
        here.state().notes.lock().delete(&id_of(key));
        here.sync().delete_entries(EntryType::Notes, vec![(id_of(key), None)]);
    }
    here.edit(&late, "changed here since");
    until("the deletions are sent", || [&gone, &pinned, &edited, &late].iter().all(|k| here.sent(k)));
    rt.block_on(here.sync().flush_and_pull()).unwrap();
    let left: u64 = rt.block_on(async {
        let url = format!("{base}/local/away/{}", away.http.device_id().unwrap());
        world.admin.http.post(url).send().await.unwrap().json().await.unwrap()
    });
    assert_eq!(left, 0, "every tombstone is pruned");
    step("the server has forgotten the deletions");

    away.sync().sync_state.lock().set_last_server_ts(now_ms() - 365 * 24 * 3600 * 1000);
    away.launch(rt);
    away.online(rt);
    assert_eq!((away.text(&gone), away.text(&pinned)), (None, None), "deleted meanwhile");
    assert_eq!(away.text(&edited), None, "the old id is deleted everywhere");
    let edited = away.state().notes.lock().all().iter().find(|n| n.content == "edited while away").map(|n| format!("note:{}", n.id));
    let edited = edited.expect("unsent text stays, as a new note");
    assert_eq!(away.text(&new).as_deref(), Some("written while away"), "never synced, so never deleted");
    assert_eq!(away.text(&kept).as_deref(), Some("kept"));
    until("the later change arrives", || away.text(&late).as_deref() == Some("changed here since"));
    until("the other device gets what was unsent", || {
        here.text(&new).is_some() && here.text(&edited).as_deref() == Some("edited while away")
    });
    let mut ids: Vec<String> = rows(rt, &here).into_iter().filter(|(_, (_, deleted))| !deleted).map(|(id, _)| id).collect();
    let mut want = [&kept, &edited, &late, &new].map(|k| id_of(k)).to_vec();
    ids.sort();
    want.sort();
    assert_eq!(ids, want, "nothing deleted came back");
    assert!(here.text(&pinned).is_none() && here.text(&gone).is_none());
    step("it drops what was deleted and keeps what was not sent");
    here.close();
    away.close();
}

#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_long_absence_format_2() {
    long_absence(false);
}

#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_long_absence_signed() {
    long_absence(true);
}

/// Somebody leaves while the owner is away: the others can still read the group
/// after a restart, and a new member gets the key from one of them. Format 2;
/// signed sharing always worked this way.
#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_key_while_the_owner_is_away() {
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    world.set("v3_enabled", serde_json::Value::Null);
    let [owner, member, leaver, late] = [("owner", 50), ("member", 51), ("leaver", 52), ("late", 53)].map(|(name, n)| {
        let d = dev(rt, base, auth, name, n, &world.account(name), [n; 32]);
        let public = B64.encode(crypto::derive_identity_keypair(&d.umk).1);
        let keys = client::RegisterKeysRequest { identity_pubkey: public, device_pubkey: B64.encode(*crypto::random_key()) };
        rt.block_on(d.http.register_keys(keys)).unwrap();
        d.launch(rt);
        d.online(rt);
        d
    });
    let group = rt.block_on(async {
        let made = owner.http.create_group(client::CreateGroupRequest { name: "One".into(), share_history: true }).await.unwrap();
        owner.sync().reconcile_groups().await;
        invite(&owner, &made.group_id, &member).await;
        invite(&owner, &made.group_id, &leaver).await;
        made.group_id
    });
    let reconcile = |d: &Dev| rt.block_on(d.sync().reconcile_groups());
    reconcile(&member);
    until("the members have the key", || member.sync().has_group_key(&group));
    let first = owner.write("before", &[&group]);
    until("the note arrives", || member.text(&first).is_some());
    let invited = rt.block_on(owner.http.send_group_invite(&group, &late.user.email)).unwrap();

    owner.offline();
    rt.block_on(leaver.http.remove_group_member(&group, &leaver.user.user_id)).unwrap();
    member.offline();
    member.launch(rt);
    assert!(!member.sync().has_group_key(&group));
    member.online(rt);
    assert!(member.sync().has_group_key(&group), "a restart does not lose the group");
    println!("ok: a member restarts while the owner is away");

    rt.block_on(late.http.accept_invite(&invited.id)).unwrap();
    reconcile(&member);
    reconcile(&late);
    assert!(late.sync().has_group_key(&group), "no need to wait for the owner");
    let second = member.write("while the owner is away", &[&group]);
    rt.block_on(late.sync().flush_and_pull()).unwrap();
    until("the new member reads both notes", || late.text(&first).is_some() && late.text(&second).is_some());
    println!("ok: a new member gets the key from another member");

    let newest = |d: &Dev| d.sync().group_keys.lock()[&group][0];
    let old = newest(&member);
    owner.online(rt);
    until("the owner replaces the key", || newest(&owner) != old);
    for d in [&member, &late] {
        until("everybody gets the new key", || newest(d) == newest(&owner));
    }
    let third = owner.write("under the new key", &[&group]);
    until("and reads with it", || [&member, &late].iter().all(|d| d.text(&third).is_some() && d.text(&first).is_some()));
    println!("ok: the owner returns and replaces the key");
    for d in [owner, member, leaver, late] {
        d.close();
    }
}

/// The rest of signing out is left alone here: it clears this computer's stored
/// session, which belongs to the installed app.
#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_signing_out_removes_the_device() {
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    let account = world.account("owner");
    let leaving = dev(rt, base, auth, "leaving", 20, &account, [1; 32]);
    let staying = dev(rt, base, auth, "staying", 21, &account, [1; 32]);
    for d in [&leaving, &staying] {
        d.launch(rt);
        d.online(rt);
    }
    let gone = leaving.http.device_id().unwrap();
    let listed = || rt.block_on(staying.http.list_devices()).unwrap().into_iter().map(|d| d.id).collect::<Vec<_>>();
    assert!(listed().contains(&gone));

    let told = Arc::new(AtomicBool::new(false));
    let heard = Arc::clone(&told);
    tauri::Listener::listen(&leaving.app, "sync:device-revoked", move |_| heard.store(true, Ordering::SeqCst));
    let changed = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&changed);
    tauri::Listener::listen(&staying.app, "sync:devices-changed", move |_| seen.store(true, Ordering::SeqCst));
    rt.block_on(leaving.sync().remove_this_device());
    until("the other device hears of it", || changed.load(Ordering::SeqCst));
    let left = listed();
    assert!(!left.contains(&gone) && left.contains(&staying.http.device_id().unwrap()), "{left:?}");
    // A request that was still running learns the same thing, and stays quiet.
    assert!(rt.block_on(leaving.http.pull_entries(None, 1)).is_err());
    std::thread::sleep(Duration::from_millis(500));
    assert!(!told.load(Ordering::SeqCst), "it was not removed by somebody else");

    for d in [leaving, staying] {
        d.close();
    }
}

#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_notice_with_a_picture() {
    use base64::Engine;
    let world = World::start();
    let (rt, base, auth) = (&world.rt, &world.base, &world.auth);
    let account = world.account("reader");
    let reader = dev(rt, base, auth, "reader", 22, &account, [1; 32]);
    reader.launch(rt);
    reader.online(rt);

    let picture = b"\x89PNG\r\n\x1a\nnot much of one";
    let title = format!("Notice {}", uuid::Uuid::new_v4());
    let send = json!({
        "title": title, "body": "Short", "level": "critical", "details": "## More", "ttl_ms": 60_000,
        "image": base64::engine::general_purpose::STANDARD.encode(picture),
    });
    rt.block_on(world.admin.call(reqwest::Method::POST, "/announcements", send));

    let feed = || reader.app.state::<AppState>().notifications.lock().all().to_vec();
    until("the notice arrives over the socket", || feed().iter().any(|n| n.title == title));
    let live = feed().into_iter().find(|n| n.title == title).unwrap();
    assert_eq!((live.data["level"].as_str(), live.data["details"].as_str()), ("critical", "## More"));
    assert!(live.data["expires_at"].parse::<u64>().unwrap() > live.created_at);

    // The refresh hands over the same notice. It must not look like a change.
    reader.app.state::<AppState>().notifications.lock().mark_read(&[live.id.clone()]);
    rt.block_on(reader.sync().pull_announcements());
    let again: Vec<_> = feed().into_iter().filter(|n| n.title == title).collect();
    assert_eq!(again.len(), 1);
    assert!(again[0].read && again[0].data == live.data);

    let id = live.id.trim_start_matches("announcement:");
    assert_eq!(rt.block_on(reader.http.announcement_image(id)).unwrap(), picture);
}
