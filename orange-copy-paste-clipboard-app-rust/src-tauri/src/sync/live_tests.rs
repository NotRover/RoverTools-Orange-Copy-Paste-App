//! The client's network layers against a real backend.
//!
//! Ignored, so no ordinary run needs a server. Point it at a throwaway one that
//! lets any email sign up, never at a real one: it creates accounts, changes a
//! server setting and suspends the account it made.
//!
//! ```text
//! OCP_LIVE_URL=http://127.0.0.1:8790 OCP_LIVE_ADMIN_KEY=... \
//!     cargo test --locked --lib live_ -- --ignored --nocapture
//! ```
//!
//! `OCP_LIVE_TLS_HOST`, if set, names a host whose TLS key exchange is printed.
//! That host gets a handshake and no request.
//!
//! Everything that needs a `tauri::AppHandle` is out of reach here: the outbox
//! loop (`send_entry`), the merge into the stores (`merge_pulled`), the socket's
//! `dispatch`, and the app's reaction to a suspension. No user id is set on the
//! clients, which is what keeps a refreshed token out of the OS keychain.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use zeroize::Zeroizing;

use super::client::{BlobUploadRequest, PulledEntry, PushEntryRequest, RegisterDeviceRequest, SyncHttpClient};
use super::conflict::{Base, View};
use super::courier::Verdict;
use super::limits::Limits;
use super::supabase::{SignUpOutcome, SupabaseAuth};
use super::trace::{Outcome, Receipts};
use super::ws_listener::{open, Socket};
use super::{bare_request, crypto, now_ms, read_verdict, wrap_for, Refusal, Sent, SharePlan};

pub(super) struct Admin {
    pub base: String,
    pub key: String,
    pub http: reqwest::Client,
}

impl Admin {
    pub(super) async fn call(&self, method: reqwest::Method, path: &str, body: Value) {
        let resp = self
            .http
            .request(method, format!("{}/internal/v1/admin{path}", self.base))
            .header("X-Admin-Key", &self.key)
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status();
        assert!(status.is_success(), "admin {path}: {status} {}", resp.text().await.unwrap());
    }
}

/// One signed-in device.
pub(super) async fn device(base: &str, auth: &Arc<SupabaseAuth>, email: &str, name: &str) -> Arc<SyncHttpClient> {
    let session = auth.sign_in_password(email, "a test password").await.expect("sign in");
    let http = SyncHttpClient::new(base.to_string(), Arc::clone(auth), None);
    http.set_access_token(session.access_token, session.expires_in);
    http.set_refresh_token(session.refresh_token);
    http.bootstrap(None).await.expect("bootstrap");
    let got = http
        .register_device(RegisterDeviceRequest {
            device_name: name.into(),
            platform: "windows".into(),
            app_version: "0.0.0-test".into(),
            device_pubkey: None,
            fingerprint: None,
        })
        .await
        .expect("register device");
    http.set_device_id(got.device_id);
    http
}

/// Read until `event` arrives, answering pings on the way.
async fn event(socket: &mut Socket, name: &str, want: impl Fn(&Value) -> bool) -> Value {
    let wait = async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    let msg: Value = serde_json::from_str(&text).unwrap();
                    if msg["event"] == name && want(&msg["payload"]) {
                        return msg["payload"].clone();
                    }
                    if msg["event"] == "ping" {
                        let _ = socket.send(Message::Text(r#"{"event":"pong"}"#.into())).await;
                    }
                }
                Some(Ok(_)) => {}
                other => panic!("socket ended while waiting for {name}: {other:?}"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(15), wait).await.unwrap_or_else(|_| panic!("no {name}"))
}

fn view(text: &str, pinned: bool) -> View {
    View { pinned, title: "List".into(), text: text.into(), ..View::default() }
}

/// A sealed note, made the way `push_item` makes one.
fn note(umk: &[u8; 32], id: &str, v: &View, base_ts: Option<u64>) -> PushEntryRequest {
    let now = now_ms();
    let cek = crypto::random_key();
    let mut req = bare_request(id, "note", "note", now, now, v.pinned);
    let nowhere = SharePlan { to: Vec::new(), left: Vec::new() };
    req.wrapped_keys = wrap_for(umk, &nowhere, &cek).unwrap();
    req.encrypted_content = crypto::encrypt(&cek, &v.text, id).unwrap();
    let meta = json!({ "title": v.title, "labels": v.labels, "pinned": v.pinned }).to_string();
    req.encrypted_metadata = crypto::encrypt(&cek, &meta, id).unwrap();
    req.base_ts = base_ts;
    req.trace_id = Some(new_id());
    req.ms = Some(12);
    req
}

fn content_key(umk: &[u8; 32], e: &PulledEntry) -> Zeroizing<[u8; 32]> {
    let wraps: HashMap<String, String> = serde_json::from_str(&e.wrapped_keys).unwrap();
    crypto::unwrap_key(umk, &wraps["personal"]).unwrap()
}

fn text_of(umk: &[u8; 32], e: &PulledEntry) -> String {
    crypto::decrypt(&content_key(umk, e), &e.encrypted_content, &e.client_id).unwrap()
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

async fn push(http: &Arc<SyncHttpClient>, req: PushEntryRequest) -> Sent {
    read_verdict(http.push_batched(req, 50).await)
}

fn accepted(sent: Sent) -> u64 {
    match sent {
        Sent::Accepted { server_ts, .. } => server_ts,
        Sent::Refused(why) => panic!("refused: {}", why.code()),
        _ => panic!("not accepted"),
    }
}

#[test]
#[ignore = "needs a throwaway backend; see the top of this file"]
fn live_client_against_a_backend() {
    let base = std::env::var("OCP_LIVE_URL").expect("OCP_LIVE_URL");
    assert!(base.starts_with("http://127.0.0.1:"), "a local throwaway server only");
    let key = std::env::var("OCP_LIVE_ADMIN_KEY").expect("OCP_LIVE_ADMIN_KEY");
    super::tls::install_default_provider();
    if let Ok(host) = std::env::var("OCP_LIVE_TLS_HOST") {
        println!("    {host} agreed on {:?}", super::tls::negotiated_with(&host));
    }
    let admin = Admin { base: base.clone(), key, http: reqwest::Client::new() };
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    rt.block_on(run(base, admin));
}

async fn run(base: String, admin: Admin) {
    let step = |what: &str| println!("ok: {what}");

    // Discovery says where to sign in.
    let found: Value = admin
        .http
        .get(format!("{base}{}", super::developer::DISCOVERY_PATH))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let auth_url = found["supabase_url"].as_str().expect("supabase_url");
    let anon = found["supabase_anon_key"].as_str().expect("supabase_anon_key");
    let auth = Arc::new(SupabaseAuth::new(auth_url, anon));

    let email = format!("live-{}@example.test", new_id());
    match auth.sign_up(&email, "a test password").await.expect("sign up") {
        SignUpOutcome::Session(_) => {}
        SignUpOutcome::ConfirmationRequired => panic!("this server wants the email confirmed"),
    }
    let a = device(&base, &auth, &email, "A").await;
    let b = device(&base, &auth, &email, "B").await;
    a.refresh_access_token().await.expect("refresh");
    step("sign up, sign in, bootstrap, device, token refresh");

    let info = a.account().await.expect("account").expect("the route exists");
    let plan = info.plan.expect("plan");
    assert_eq!((plan.key.as_str(), plan.in_grace), ("free", false));
    let public = a.server_settings().await.expect("discovery");
    assert!(!public.settings.is_empty() && !info.settings.is_empty());
    println!("    limits: {:?}", Limits::default().with(&info.settings));
    step("discovery settings and GET /account");

    let mut live = open(&b).await.expect("socket");
    let umk = [9u8; 32];

    // A backlog in batches, received live on the other device.
    let ids: Vec<String> = (0..30).map(|_| new_id()).collect();
    let tasks: Vec<_> = ids
        .iter()
        .map(|id| {
            let (a, req) = (Arc::clone(&a), note(&umk, id, &view(id, false), None));
            tokio::spawn(async move { push(&a, req).await })
        })
        .collect();
    let mut ts = HashMap::new();
    for (id, t) in ids.iter().zip(tasks) {
        ts.insert(id.clone(), accepted(t.await.unwrap()));
    }
    step("30 items pushed through the courier");
    for _ in &ids {
        let e = event(&mut live, "sync:entry", |_| true).await;
        let e: PulledEntry = serde_json::from_value(e).expect("a live row parses");
        assert_eq!(text_of(&umk, &e), e.client_id);
        assert_eq!(e.server_ts, ts[&e.client_id], "the push and the socket name one version");
        assert!(e.trace_id.is_some());
    }
    step("all 30 received live on the second device and decrypted");

    // One bad item in a batch.
    let bad = {
        let mut req = note(&umk, &new_id(), &view("x", false), None);
        req.space_ids = vec![new_id()];
        req
    };
    let (good, bad) = tokio::join!(push(&a, note(&umk, &new_id(), &view("y", false), None)), push(&a, bad));
    accepted(good);
    assert!(matches!(bad, Sent::Refused(Refusal::NotAMember)));
    let batch = [note(&umk, &new_id(), &view("x", false), None), {
        let mut req = note(&umk, &new_id(), &view("x", false), None);
        req.space_ids = vec![new_id()];
        req
    }];
    let err = a.push_entries(&batch).await.unwrap_err();
    assert_eq!((err.status, Refusal::from_error(&err)), (Some(422), Refusal::NotAMember));
    step("a bad item fails its whole request with 422, and alone through the courier");

    // Both devices change one note, from the same version.
    let id = &ids[0];
    let first = ts[id];
    let old = Base::of(&umk, id, first, Vec::new(), &view(id, false));
    let theirs_ts = accepted(push(&b, note(&umk, id, &view("from b", true), Some(first))).await);
    let mine = view("from a", false);
    let Sent::Newer(current) = push(&a, note(&umk, id, &mine, Some(first))).await else {
        panic!("expected newer_version with the stored row");
    };
    assert_eq!((current.server_ts, text_of(&umk, &current).as_str()), (theirs_ts, "from b"));
    assert!(current.pinned && current.user_id.is_some() && current.deleted_at.is_none());
    let merged = old.combine(&umk, id, &mine, &view("from b", true));
    assert_eq!(merged.spare, Some(("List".into(), "from a".into())), "both texts survive");
    // A change to something else goes through on top of theirs.
    let next = View { labels: vec!["Home".into()], ..view("from b", true) };
    let after = accepted(push(&a, note(&umk, id, &next, Some(current.server_ts))).await);
    assert!(after > theirs_ts);
    step("base_ts conflict returned `current`, and the resend was accepted");

    // A deletion wins, and an edit that names it brings the note back.
    let mut gone = super::tombstone_req(&umk, id, "note", Vec::new(), now_ms()).unwrap();
    gone.trace_id = Some(new_id());
    let gone_ts = accepted(push(&b, gone).await);
    let Sent::Newer(current) = push(&a, note(&umk, id, &mine, Some(after))).await else {
        panic!("expected newer_version for the deleted row");
    };
    assert_eq!((current.server_ts, current.deleted_at.is_some()), (gone_ts, true));
    accepted(push(&a, note(&umk, id, &mine, Some(gone_ts))).await);
    step("an edit to a deleted note is told so, and brings it back when it names the deletion");

    // Receipts.
    let req = note(&umk, &new_id(), &view("receipt", false), None);
    let (trace, item) = (req.trace_id.clone().unwrap(), req.client_id.clone());
    accepted(push(&a, req).await);
    event(&mut live, "sync:entry", |p| p["client_id"] == item.as_str()).await;
    let receipts = Receipts::default();
    receipts.note(Some(&trace), &format!("note:{item}"), Outcome::Applied, None, now_ms());
    b.send_receipts(&receipts.take(now_ms())).await.expect("receipts");
    let seen: Value = admin
        .http
        .get(format!("{base}/api/v1/sync/traces/{trace}"))
        .bearer_auth(a.current_access_token().unwrap())
        .header("X-Device-Id", a.device_id().unwrap())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let devices = seen["devices"].as_array().expect("devices");
    let b_id = b.device_id().unwrap();
    let of_b = devices.iter().find(|d| d["device_id"] == b_id.as_str()).expect("device B is listed");
    assert_eq!((&of_b["state"], &seen["action"]["ms"]), (&json!("applied"), &json!(12)));
    step("receipt posted and shown by GET /sync/traces");

    // An image, with no confirm-upload.
    let image = new_id();
    let bytes = vec![7u8; 200_000];
    let mut req = note(&umk, &image, &view("{\"mime\":\"image/png\"}", false), None);
    (req.entry_type, req.kind) = ("clipboard".into(), "image".into());
    let wraps: HashMap<String, String> = serde_json::from_str(&req.wrapped_keys).unwrap();
    let cek = crypto::unwrap_key(&umk, &wraps["personal"]).unwrap();
    let sealed = crypto::encrypt_bytes(&cek, &bytes, &image).unwrap();
    let up = a
        .request_blob_upload(BlobUploadRequest {
            mime_type: "image/png".into(),
            size_bytes: sealed.len() as u64,
            checksum: crypto::sha256_hex(&sealed),
        })
        .await
        .expect("upload request");
    req.blob_size = Some(sealed.len() as u64);
    req.blob_key = Some(up.blob_key.clone());
    let early = push(&a, req.clone()).await;
    assert!(
        matches!(early, Sent::Refused(Refusal::InvalidBlob)),
        "a file that never arrived is refused with the code the confirm fallback looks for"
    );
    a.upload_blob_bytes(&up.presigned_put_url, sealed, "image/png").await.expect("upload");
    accepted(push(&a, req).await);
    let e = event(&mut live, "sync:entry", |p| p["client_id"] == image.as_str()).await;
    let e: PulledEntry = serde_json::from_value(e).unwrap();
    let url = b.blob_download_url(e.blob_key.as_deref().unwrap()).await.expect("download url");
    let got = b.download_blob_bytes(&url.presigned_get_url).await.expect("download");
    assert_eq!(crypto::decrypt_bytes(&content_key(&umk, &e), &got, &image).unwrap(), bytes);
    step("image pushed without confirm-upload, and opened on the second device");

    // The same rows by pull.
    let page = b.pull_entries(None, 500).await.expect("pull");
    assert!(page.entries.iter().any(|e| e.client_id == image) && !page.removals_incomplete);
    assert!(page.entries.iter().all(|e| e.format.is_none_or(|f| f <= super::ROW_FORMAT)));
    let long_ago = now_ms() - 200 * 24 * 60 * 60 * 1000;
    assert!(b.pull_entries(Some(long_ago), 1).await.expect("old pull").removals_incomplete);
    step("pull, and removals_incomplete for an old cursor");

    // A changed setting reaches a connected device.
    admin.call(reqwest::Method::PUT, "/settings/push_batch", json!({ "value": 7, "reason": "live test" })).await;
    event(&mut live, "config:changed", |_| true).await;
    let mut seen = 0;
    for _ in 0..20 {
        let info = b.account().await.unwrap().unwrap();
        seen = Limits::default().with(&info.settings).push_batch;
        if seen == 7 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    admin.call(reqwest::Method::PUT, "/settings/push_batch", json!({ "value": null, "reason": "live test" })).await;
    assert_eq!(seen, 7);
    step("config:changed, and the new push_batch read back");

    // Suspension.
    let told = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&told);
    a.set_suspended_hook(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    let user = a.bootstrap(None).await.unwrap().user_id;
    admin.call(reqwest::Method::POST, &format!("/users/{user}/suspend"), json!({ "reason": "live test" })).await;
    event(&mut live, "account:closed", |_| true).await;
    let err = a.account().await.expect_err("a suspended account is refused");
    assert!(err.is_suspended(), "{err}");
    let sent = a.push_batched(note(&umk, &new_id(), &view("z", false), None), 50).await;
    assert!(matches!(&sent, Verdict::Failed(e) if e.is_suspended()), "{sent:?}");
    assert!(matches!(read_verdict(sent), Sent::Later), "the item waits, and is not refused");
    assert_eq!(told.load(Ordering::SeqCst), 2);
    let why = open(&a).await.expect_err("no socket for a suspended account");
    println!("    the socket answers: {why}");
    step("account:closed on the socket, account_suspended over HTTP");
}
