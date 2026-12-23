//! Moving the account from encryption format 2 to format 3.
//! `signed_objects/FORMAT.md` says what 3 changes.
//!
//! Each of the account's old rows is opened and sealed again from the server's
//! own copy, so an item that is not on this device moves as well, and nothing
//! stored here is touched. No progress is saved: the server is asked which rows
//! are still old, so after a crash or a lost answer this simply runs again.
//!
//! The marker comes last. From then on every device refuses this account's old
//! rows, and the server refuses new ones.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use futures_util::future::join_all;

use super::client::{PulledEntry, PushEntryRequest, SyncHttpClient};
use super::courier::Verdict;
use super::signed_sync::SignedSync;
use super::*;

/// How many rows are on their way at once.
const AT_ONCE: usize = 50;

/// What came of one old row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Moved {
    Yes,
    /// It waits: for a space, for room, for the server.
    Later,
    /// Nobody can open it, so there is nothing to move.
    Unreadable,
}

/// This account's rows still in format 2, and how many of them have an id from
/// before ids were UUIDs. Every device refuses those (`is_canonical_uuid`), and
/// format 3 cannot hold them, so waiting for them would never end.
fn old_rows<'a>(entries: &'a [PulledEntry], me: &Option<String>) -> (Vec<&'a PulledEntry>, usize) {
    let (rows, odd): (Vec<_>, Vec<_>) = entries
        .iter()
        .filter(|e| e.format != Some(3) && e.user_id == *me)
        .partition(|e| is_canonical_uuid(&e.client_id));
    (rows, odd.len())
}

impl SyncClient {
    /// Go on moving the account, away from the caller. Runs after every pull
    /// until the account has moved.
    pub(super) fn move_account_soon(&self) {
        let Some(signed) = self.signed().filter(|s| !s.has_moved()) else { return };
        let sync = self.app.state::<crate::state::AppState>().sync_client.lock().clone();
        let Some(sync) = sync else { return };
        if self.moving.swap(true, Ordering::SeqCst) {
            return;
        }
        self.handle.spawn(async move {
            match sync.move_account(&signed).await {
                Ok(0) => {}
                Ok(left) => log::info!(target: "sync", "account move: {left} items still wait"),
                Err(e) => log::warn!(target: "sync", "account move: {e}"),
            }
            sync.moving.store(false, Ordering::SeqCst);
        });
    }

    /// Returns how many items have to wait. The account has moved when none do.
    async fn move_account(self: &Arc<Self>, signed: &Arc<SignedSync>) -> Result<usize, String> {
        let http = self.http().filter(|h| h.is_authenticated()).ok_or("not signed in")?;
        if signed.start_lists(&http.list_spaces().await?) {
            self.reconcile_spaces().await;
        }
        let joined = self.joined.lock().clone().ok_or("the spaces are not known yet")?;
        loop {
            let (mut moved, mut later, mut unreadable) = (0, 0, 0);
            self.invalidate_blob_budget();
            let mut cursor = None;
            loop {
                if self.quitting.load(Ordering::SeqCst) || self.halted().is_some() {
                    return Err("syncing stopped".into());
                }
                let page = http.pull_entries(cursor, 500).await?;
                let me = self.self_user_id();
                let (old, odd) = old_rows(&page.entries, &me);
                unreadable += odd;
                for some in old.chunks(AT_ONCE) {
                    for outcome in join_all(some.iter().map(|e| self.move_row(signed, &http, &joined, e))).await {
                        match outcome {
                            Moved::Yes => moved += 1,
                            Moved::Later => later += 1,
                            Moved::Unreadable => unreadable += 1,
                        }
                    }
                }
                match page.next_cursor {
                    next @ Some(_) if next != cursor => cursor = next,
                    _ => break,
                }
            }
            if later > 0 {
                // What moved may have made room for a file that did not fit.
                if moved > 0 {
                    continue;
                }
                return Ok(later);
            }
            // Only a walk that found nothing to move says that all have moved.
            if moved == 0 {
                if unreadable > 0 {
                    log::warn!(target: "sync", "account move: {unreadable} items could not be opened and stay behind");
                }
                signed.store_marker().await?;
                log::info!(target: "sync", "account move: done");
                return Ok(0);
            }
        }
    }

    async fn move_row(&self, signed: &SignedSync, http: &Arc<SyncHttpClient>, joined: &HashSet<String>, e: &PulledEntry) -> Moved {
        let key = format!("{}:{}", if e.entry_type == "note" { "note" } else { "clipboard" }, e.client_id);
        // A change made here goes out by itself, in the new format.
        if self.outbox.lock().due().contains(&key) || self.in_flight.lock().contains(&key) {
            return Moved::Later;
        }
        let entry = if e.deleted_at.is_some() {
            signed.reseal_deletion(e)
        } else {
            let spaces: Vec<String> = e.space_ids.iter().filter(|s| joined.contains(*s)).cloned().collect();
            if spaces.iter().any(|s| !signed.space_ready(s)) {
                return Moved::Later;
            }
            let (content, metadata, file) = match self.open_old_row(http, e).await {
                Ok(opened) => opened,
                Err(outcome) => return outcome,
            };
            let _upload = match file.is_some() {
                true => Some(Arc::clone(&self.uploads).acquire_owned().await),
                false => None,
            };
            let limit = self.limits.lock().blob_bytes;
            signed.reseal(e, content, metadata, file, &spaces, limit, &self.blob_budget).await
        };
        let entry = match entry {
            Ok(entry) => entry,
            Err(why) => {
                log::warn!(target: "sync", "account move: {key}: {why}");
                return Moved::Later;
            }
        };
        let mut unused = BlobReleaseGuard {
            http: Some(Arc::clone(http)),
            blob_key: entry.blob_key.clone(),
            size: entry.blob_size.unwrap_or(0),
            budget: Arc::clone(&self.blob_budget),
        };
        let mut req: PushEntryRequest = entry.clone().into();
        // Refused when another device changed the item since it was read here.
        req.base_ts = Some(e.server_ts);
        let max_items = self.limits.lock().push_batch as usize;
        match http.push_batched(req, max_items).await {
            Verdict::Accepted(_) => {
                unused.disarm();
                signed.record_pushed(&key, &entry);
                if e.blob_key.is_some() {
                    // The old file no longer counts, so ask the server again how
                    // much room there is. A nearly full account moves this way.
                    self.invalidate_blob_budget();
                }
                Moved::Yes
            }
            Verdict::Conflict(c) => {
                log::warn!(target: "sync", "account move: {key}: {}", c.reason);
                Moved::Later
            }
            // It may have arrived. The server keeps the upload if so.
            Verdict::Silent | Verdict::Failed(_) => Moved::Later,
        }
    }

    /// The content, the metadata and the file of an old row.
    async fn open_old_row(&self, http: &SyncHttpClient, e: &PulledEntry) -> Result<(String, serde_json::Value, Option<Vec<u8>>), Moved> {
        let umk = self.umk_clone().ok_or(Moved::Later)?;
        let (cek, _) = self.unwrap_cek(&umk, e).ok_or(Moved::Unreadable)?;
        let open = |text: &str| crypto::decrypt(&cek, text, &e.client_id).map_err(|_| Moved::Unreadable);
        let content = open(&e.encrypted_content)?;
        let metadata = match &e.encrypted_metadata {
            Some(text) => serde_json::from_str(&open(text)?).unwrap_or_default(),
            None => serde_json::json!({}),
        };
        let Some(blob_key) = &e.blob_key else { return Ok((content, metadata, None)) };
        let _download = Arc::clone(&self.uploads).acquire_owned().await;
        let url = http.blob_download_url(blob_key).await.map_err(|_| Moved::Later)?;
        let sealed = http.download_blob_bytes(&url.presigned_get_url).await.map_err(|e| {
            // The storage no longer has it, and will not tomorrow.
            if e.ends_with(" 404") { Moved::Unreadable } else { Moved::Later }
        })?;
        let file = crypto::decrypt_bytes(&cek, &sealed, &e.client_id).map_err(|_| Moved::Unreadable)?;
        Ok((content, metadata, Some(file)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_with_an_old_number_for_an_id_does_not_hold_up_the_move() {
        let row = |id: &str, user: &str, format: u32| -> PulledEntry {
            serde_json::from_value(serde_json::json!({
                "id": "s", "client_id": id, "entry_type": "clipboard", "user_id": user,
                "device_id": "d", "encrypted_content": "", "created_at": 1, "updated_at": 1,
                "deleted_at": 2, "server_ts": 3, "format": format,
            }))
            .unwrap()
        };
        let id = "6d55789b-ac58-41f1-91f0-e2134ffc104d";
        let page = [row("161", "me", 2), row(id, "me", 2), row(id, "me", 3), row("7", "somebody", 2)];
        let (old, odd) = old_rows(&page, &Some("me".into()));
        assert_eq!((old.len(), old[0].client_id.as_str(), odd), (1, id, 1));
    }
}
