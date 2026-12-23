//! Puts pushes into requests.
//!
//! Every changed item has its own task, which hands its finished request over
//! here and waits for its own answer. An item that arrives while nothing is
//! being sent goes out at once, alone. What arrives while requests are out
//! collects, and the next request takes as much of it as fits. So a single copy
//! waits for nothing, and a backlog costs a few requests instead of one each.
//!
//! The server judges a request as a whole for some faults: a 422 undoes every
//! item in it. Those items are then sent one at a time, so a bad one holds back
//! only itself.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::{oneshot, Semaphore};

use crate::sync::client::{AcceptedEntry, ApiError, ConflictEntry, PushEntryRequest, PushResult};

/// Requests out at the same time. More than one, so a slow one does not hold up
/// a copy made meanwhile; few, so a backlog has time to collect.
const LANES: usize = 3;

/// Item bytes in one request. The server takes a body of 8 MB; the rest is for
/// field names and escaping, which this count leaves out.
const REQUEST_BYTES: usize = 7 * 1024 * 1024;

/// The server's answer for one item.
#[derive(Debug)]
pub enum Verdict {
    Accepted(AcceptedEntry),
    Conflict(ConflictEntry),
    /// The request worked and says nothing about this item.
    Silent,
    Failed(ApiError),
}

struct Parcel {
    req: PushEntryRequest,
    answer: oneshot::Sender<Verdict>,
}

pub struct Courier {
    waiting: Mutex<VecDeque<Parcel>>,
    lanes: Semaphore,
}

impl Default for Courier {
    fn default() -> Self {
        Self { waiting: Mutex::new(VecDeque::new()), lanes: Semaphore::new(LANES) }
    }
}

/// Bytes an item adds to a request.
fn weight(req: &PushEntryRequest) -> usize {
    let shares: usize = req.shares.values().chain(req.removals.values()).map(String::len).sum();
    req.encrypted_content.len() + req.encrypted_metadata.len() + req.wrapped_keys.len() + shares + 1024
}

/// A failure that may be one item's fault. A 500 counts: an item that breaks
/// the server would otherwise take every item sent with it down, forever.
fn may_be_one_item(e: &ApiError) -> bool {
    e.is_permanent_rejection() || e.status == Some(500)
}

impl Courier {
    /// Send `req` with whatever else is waiting, up to `max_items` together, and
    /// return the answer for it. `post` sends one request.
    pub async fn send<P, F>(&self, req: PushEntryRequest, max_items: usize, post: P) -> Verdict
    where
        P: Fn(Arc<Vec<PushEntryRequest>>) -> F,
        F: Future<Output = Result<PushResult, ApiError>>,
    {
        let (answer, mut mine) = oneshot::channel();
        self.waiting.lock().push_back(Parcel { req, answer });
        loop {
            tokio::select! {
                biased;
                got = &mut mine => return got.unwrap_or(Verdict::Silent),
                lane = self.lanes.acquire() => {
                    let batch = self.load(max_items);
                    if batch.is_empty() {
                        // Somebody else's request has mine in it.
                        drop(lane);
                        return mine.await.unwrap_or(Verdict::Silent);
                    }
                    deliver(batch, &post).await;
                }
            }
        }
    }

    /// Take the oldest items that fit one request. One item always fits.
    fn load(&self, max_items: usize) -> Vec<Parcel> {
        let mut waiting = self.waiting.lock();
        let mut batch: Vec<Parcel> = Vec::new();
        let mut bytes = 0;
        while let Some(next) = waiting.front() {
            bytes += weight(&next.req);
            if !batch.is_empty() && (batch.len() >= max_items || bytes > REQUEST_BYTES) {
                break;
            }
            batch.extend(waiting.pop_front());
        }
        batch
    }
}

async fn deliver<P, F>(batch: Vec<Parcel>, post: &P)
where
    P: Fn(Arc<Vec<PushEntryRequest>>) -> F,
    F: Future<Output = Result<PushResult, ApiError>>,
{
    let (reqs, answers): (Vec<_>, Vec<_>) = batch.into_iter().map(|p| (p.req, p.answer)).unzip();
    let reqs = Arc::new(reqs);
    match post(Arc::clone(&reqs)).await {
        Err(e) if reqs.len() > 1 && may_be_one_item(&e) => {
            for (req, answer) in reqs.iter().zip(answers) {
                let alone = post(Arc::new(vec![req.clone()])).await;
                let _ = answer.send(verdicts(std::slice::from_ref(req), alone).remove(0));
            }
        }
        result => {
            for (verdict, answer) in verdicts(&reqs, result).into_iter().zip(answers) {
                let _ = answer.send(verdict);
            }
        }
    }
}

/// Each item's own answer, in the order the items were sent.
fn verdicts(reqs: &[PushEntryRequest], result: Result<PushResult, ApiError>) -> Vec<Verdict> {
    let mut result = match result {
        Ok(r) => r,
        Err(e) => return reqs.iter().map(|_| Verdict::Failed(e.clone())).collect(),
    };
    reqs.iter()
        .map(|req| {
            if let Some(i) = result.accepted.iter().position(|a| a.client_id == req.client_id) {
                return Verdict::Accepted(result.accepted.swap_remove(i));
            }
            match result.conflicts.iter().position(|c| c.client_id == req.client_id) {
                Some(i) => Verdict::Conflict(result.conflicts.swap_remove(i)),
                None => Verdict::Silent,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn req(id: &str, bytes: usize) -> PushEntryRequest {
        let mut r = crate::sync::bare_request(id, "note", "note", 1, 1, false);
        r.encrypted_content = "a".repeat(bytes);
        r
    }

    /// A server that takes everything except the ids in `bad`, which make it
    /// refuse the whole request with `status`.
    struct Server {
        log: Mutex<Vec<Vec<String>>>,
        bad: Vec<&'static str>,
        status: u16,
        slow: Duration,
    }

    impl Server {
        fn new(bad: &[&'static str], status: u16) -> Arc<Self> {
            Arc::new(Self { log: Mutex::default(), bad: bad.to_vec(), status, slow: Duration::from_millis(30) })
        }

        async fn post(self: Arc<Self>, reqs: Arc<Vec<PushEntryRequest>>) -> Result<PushResult, ApiError> {
            let ids: Vec<String> = reqs.iter().map(|r| r.client_id.clone()).collect();
            self.log.lock().push(ids.clone());
            tokio::time::sleep(self.slow).await;
            if ids.iter().any(|id| self.bad.contains(&id.as_str())) {
                return Err(ApiError { status: Some(self.status), message: "push 422: not_a_member".into() });
            }
            let accepted = ids
                .into_iter()
                .map(|id| AcceptedEntry { server_id: format!("s-{id}"), client_id: id, server_ts: 9 })
                .collect();
            Ok(PushResult { accepted, conflicts: Vec::new() })
        }
    }

    fn run(server: &Arc<Server>, items: Vec<PushEntryRequest>, max: usize) -> Vec<(String, Verdict)> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let courier = Arc::new(Courier::default());
        rt.block_on(async {
            let tasks: Vec<_> = items
                .into_iter()
                .map(|r| {
                    let (courier, server) = (Arc::clone(&courier), Arc::clone(server));
                    tokio::spawn(async move {
                        let id = r.client_id.clone();
                        let got = courier.send(r, max, |b| Arc::clone(&server).post(b)).await;
                        (id, got)
                    })
                })
                .collect();
            let mut out = Vec::new();
            for t in tasks {
                out.push(t.await.unwrap());
            }
            out
        })
    }

    #[test]
    fn a_backlog_goes_out_in_batches_and_every_item_gets_its_own_answer() {
        let server = Server::new(&[], 422);
        let got = run(&server, (0..60).map(|i| req(&format!("i{i}"), 10)).collect(), 20);
        for (id, verdict) in &got {
            assert!(matches!(verdict, Verdict::Accepted(a) if a.server_id == format!("s-{id}")), "{id}: {verdict:?}");
        }
        let log = server.log.lock();
        assert!(log.len() < 12, "{} requests for 60 items", log.len());
        assert!(log.iter().all(|b| b.len() <= 20));
        assert_eq!(log.iter().map(Vec::len).sum::<usize>(), 60, "nothing sent twice");
    }

    #[test]
    fn one_item_goes_at_once_and_alone() {
        let server = Server::new(&[], 422);
        let got = run(&server, vec![req("a", 10)], 50);
        assert!(matches!(got[0].1, Verdict::Accepted(_)));
        assert_eq!(*server.log.lock(), vec![vec!["a".to_string()]]);
    }

    #[test]
    fn a_request_stays_under_the_size_the_server_takes() {
        let courier = Courier::default();
        let push = |bytes| {
            let (answer, _rx) = oneshot::channel();
            courier.waiting.lock().push_back(Parcel { req: req("x", bytes), answer });
        };
        for bytes in [3 << 20, 3 << 20, 3 << 20, 9 << 20, 10] {
            push(bytes);
        }
        let sizes: Vec<usize> = std::iter::from_fn(|| Some(courier.load(50).len()).filter(|n| *n > 0)).collect();
        assert_eq!(sizes, [2, 1, 1, 1], "two of 3 MB fit, and one over the limit still goes, alone");
    }

    #[test]
    fn one_bad_item_holds_back_only_itself() {
        for status in [422, 500] {
            let server = Server::new(&["i7"], status);
            let got = run(&server, (0..30).map(|i| req(&format!("i{i}"), 10)).collect(), 50);
            for (id, verdict) in &got {
                match verdict {
                    Verdict::Accepted(_) => assert_ne!(id, "i7"),
                    Verdict::Failed(e) => assert_eq!((id.as_str(), e.status), ("i7", Some(status))),
                    other => panic!("{id}: {other:?}"),
                }
            }
        }
    }

    /// Sending fifty items one at a time to a server that is down helps nobody.
    #[test]
    fn a_server_that_is_down_is_not_asked_once_per_item() {
        let server = Server::new(&["i7"], 503);
        run(&server, (0..30).map(|i| req(&format!("i{i}"), 10)).collect(), 50);
        assert_eq!(server.log.lock().iter().map(Vec::len).sum::<usize>(), 30);
    }
}
