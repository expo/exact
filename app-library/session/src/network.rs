//! Event-driven pooled HTTP requests for compiled app libraries (LLP 1279, LLP 1279.000 D4).
//!
//! No concurrency cap and no thread per request: every request runs through
//! [`exact_service_http::HttpExchange`] over one platform [`AsyncHttpClient`] per opened library,
//! closed when that opening or the session ends (P12). Replies on native hosts have no 16 MB cap.

use exact_library_carrier::{Replies, Reply, Request, Services, Table, Timeout, Token};
use exact_service_authority::CapSecSession;
use exact_service_http::{
    AsyncHttpClient, CarrierError, HopOutcome, HopReply, HopTimeout, HttpExchange,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

/// Creates one pooled asynchronous HTTP client for one opened library.
pub type MakeClient = dyn Fn() -> Result<Arc<dyn AsyncHttpClient>, String> + Send + Sync;

pub struct Network(Arc<Shared>);

struct Shared {
    session: CapSecSession,
    make_client: Arc<MakeClient>,
    replies: Replies,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    closed: bool,
    next_hop: u64,
    /// One platform connection pool per library opening, dropped when the opening closes (P12).
    clients: BTreeMap<u64, Arc<dyn AsyncHttpClient>>,
    /// Live requests mapped to `(current_hop_id, client)` for cancellation and redirect fencing.
    active: BTreeMap<Token, (u64, Arc<dyn AsyncHttpClient>)>,
}

/// Cancels all in-flight requests and drops every per-opening connection pool when the session
/// closes, even if a library's own thread is still inside a turn.
pub struct Closes(Arc<Mutex<State>>);

impl Drop for Closes {
    fn drop(&mut self) {
        let (active, clients) = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            state.closed = true;
            (
                std::mem::take(&mut state.active),
                std::mem::take(&mut state.clients),
            )
        };
        for (_, (hop_id, client)) in active {
            client.cancel(hop_id);
        }
        drop(clients);
    }
}

fn map_timeout(timeout: Timeout) -> HopTimeout {
    match timeout {
        Timeout::Idle => HopTimeout::Idle,
        Timeout::None => HopTimeout::None,
        Timeout::LimitMs(ms) => HopTimeout::LimitMs(ms),
    }
}

fn format_error(url: &str, why: CarrierError) -> String {
    match why {
        CarrierError::Denied(denial) => {
            format!(
                "{url} is outside grants in app.json: {}",
                denial.operation_summary
            )
        }
        CarrierError::InvalidInput(why)
        | CarrierError::HeapBudgetExceeded(why)
        | CarrierError::Transport(why) => why,
    }
}

impl Network {
    pub fn new(
        grants: &str,
        make_client: Arc<MakeClient>,
    ) -> Result<(impl FnOnce(Replies) -> Self, Closes), String> {
        // Other grants, such as the ones of modules, are not for requests.
        let fetch: Vec<_> = grants
            .lines()
            .filter(|line| line.split_whitespace().next() == Some("net.fetch"))
            .collect();
        let policy = exact_grants::policy::AppGrantPolicy {
            app: exact_grants::GrantSet::parse(&fetch.join("\n"))?,
            ..exact_grants::policy::AppGrantPolicy::empty()
        };
        let policy = policy.resolve(&Default::default());
        let session = CapSecSession::new(Arc::new(policy.map_err(|why| why.join("; "))?));
        let state = Arc::<Mutex<State>>::default();
        let closes = Closes(state.clone());
        let network = move |replies| {
            Self(Arc::new(Shared {
                session,
                make_client,
                replies,
                state,
            }))
        };
        Ok((network, closes))
    }
}

impl Services for Network {
    fn send(&mut self, token: Token, request: Request) {
        let url = request.url.clone();
        let body = request
            .body
            .map_or_else(Vec::new, |body| body.bytes().to_vec());
        let exchange = match HttpExchange::new(
            self.0.session.clone(),
            exact_grants::policy::APP_PRINCIPAL,
            request.url,
            &request.method,
            request.headers,
            body,
            // Replies on native hosts are bounded only by memory (LLP 1279, step 2).
            None,
            map_timeout(request.timeout),
        ) {
            Ok(exchange) => exchange.with_tag(token.call_id()),
            Err(why) => {
                self.0.replies.give(token, Err(format_error(&url, why)));
                return;
            }
        };
        self.0.start_hop(token, None, exchange, &url);
    }

    fn stop(&mut self, token: Token) {
        let cancelled = self
            .0
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active
            .remove(&token);
        if let Some((hop_id, client)) = cancelled {
            client.cancel(hop_id);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        let (cancelled, client) = {
            let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
            let cancelled: Vec<_> = state
                .active
                .extract_if(.., |token, _| token.opening() == opening)
                .map(|(_, entry)| entry)
                .collect();
            let client = state.clients.remove(&opening);
            (cancelled, client)
        };
        for (hop_id, client) in cancelled {
            client.cancel(hop_id);
        }
        drop(client);
    }

    fn clock(&mut self) -> Option<exact_library_carrier::ClockSample> {
        None
    }

    fn service(&mut self, op: exact_library_carrier::ServiceOp) {
        exact_library_carrier::refuse_unsupported_service(
            &self.0.replies,
            op,
            "this host does not provide this service",
        );
    }
}

impl Shared {
    fn start_hop(
        self: &Arc<Self>,
        token: Token,
        prev_hop: Option<u64>,
        mut exchange: HttpExchange,
        fallback_url: &str,
    ) {
        let mut admitted = match exchange.next_hop() {
            Ok(admitted) => admitted,
            Err(why) => {
                if self.finish_token(token, prev_hop) {
                    self.replies
                        .give(token, Err(format_error(fallback_url, why)));
                }
                return;
            }
        };

        let opening = token.opening();
        let reserved = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            if let Some(prev) = prev_hop {
                if !state.active.get(&token).is_some_and(|(id, _)| *id == prev) {
                    return;
                }
            }
            if let Some(chosen) = state.clients.get(&opening).cloned() {
                state.next_hop = state.next_hop.wrapping_add(1).max(1);
                let hop_id = state.next_hop;
                state.active.insert(token, (hop_id, chosen.clone()));
                Some((hop_id, chosen))
            } else {
                None
            }
        };

        let (hop_id, chosen_client) = match reserved {
            Some(pair) => pair,
            None => {
                let client = match (self.make_client)() {
                    Ok(client) => client,
                    Err(why) => {
                        if self.finish_token(token, prev_hop) {
                            self.replies.give(token, Err(why));
                        }
                        return;
                    }
                };
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if state.closed {
                    return;
                }
                if let Some(prev) = prev_hop {
                    if !state.active.get(&token).is_some_and(|(id, _)| *id == prev) {
                        return;
                    }
                }
                let chosen = state.clients.entry(opening).or_insert(client).clone();
                state.next_hop = state.next_hop.wrapping_add(1).max(1);
                let hop_id = state.next_hop;
                state.active.insert(token, (hop_id, chosen.clone()));
                (hop_id, chosen)
            }
        };

        let shared = self.clone();
        let hop_url = admitted.request.url.clone();
        // Move headers and body into the transport request; `finish_hop` only uses `url`/`origin`.
        let hop_req = exact_service_http::HopRequest {
            url: hop_url.clone(),
            origin: admitted.request.origin.clone(),
            method: admitted.request.method,
            headers: std::mem::take(&mut admitted.request.headers),
            body: std::mem::take(&mut admitted.request.body),
            timeout: admitted.request.timeout,
            writes: admitted.request.writes,
            tag: admitted.request.tag,
        };
        chosen_client.start(
            hop_id,
            hop_req,
            Box::new(move |result| {
                shared.on_hop_done(token, hop_id, exchange, admitted, hop_url, result);
            }),
        );
    }

    fn on_hop_done(
        self: Arc<Self>,
        token: Token,
        hop_id: u64,
        mut exchange: HttpExchange,
        admitted: exact_service_http::AdmittedHop,
        hop_url: String,
        result: Result<HopReply, String>,
    ) {
        if !self.is_live(token, hop_id) {
            return;
        }
        let outcome = match result {
            Ok(reply) => exchange.finish_hop(admitted, reply),
            Err(error) => Err(exchange.fail_hop(admitted, error)),
        };
        match outcome {
            Ok(HopOutcome::Complete(reply)) => {
                if self.finish_token(token, Some(hop_id)) {
                    self.replies.give(
                        token,
                        Ok(Reply {
                            status: reply.status,
                            headers: reply.headers,
                            body: Table::new(&reply.body),
                        }),
                    );
                }
            }
            Ok(HopOutcome::Redirect) => {
                self.start_hop(token, Some(hop_id), exchange, &hop_url);
            }
            Err(why) => {
                if self.finish_token(token, Some(hop_id)) {
                    self.replies.give(token, Err(format_error(&hop_url, why)));
                }
            }
        }
    }

    fn is_live(&self, token: Token, hop_id: u64) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        !state.closed
            && state
                .active
                .get(&token)
                .is_some_and(|(id, _)| *id == hop_id)
    }

    fn finish_token(&self, token: Token, expected_hop: Option<u64>) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            return false;
        }
        match expected_hop {
            None => true,
            Some(hop_id) => {
                if state
                    .active
                    .get(&token)
                    .is_some_and(|(id, _)| *id == hop_id)
                {
                    state.active.remove(&token);
                    true
                } else {
                    false
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_library_carrier::AnswerValue;
    use exact_library_carrier::{abi, Carrier, Library};
    use exact_service_http::{HopRequest, OnHopDone};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    };

    fn said(error: exact_app::http::Error) -> String {
        let error = exact_app::Error::from(error);
        format!("{}:{}", error.code, error.message)
    }

    #[derive(Default)]
    struct MockPoolState {
        created: AtomicUsize,
        dropped: AtomicUsize,
        cancelled: AtomicUsize,
        in_flight: Mutex<BTreeMap<u64, (HopRequest, OnHopDone)>>,
    }

    struct MockClient(Arc<MockPoolState>);

    impl Drop for MockClient {
        fn drop(&mut self) {
            self.0.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl AsyncHttpClient for MockClient {
        fn start(&self, id: u64, req: HopRequest, done: OnHopDone) {
            self.0.in_flight.lock().unwrap().insert(id, (req, done));
        }

        fn cancel(&self, id: u64) {
            self.0.cancelled.fetch_add(1, Ordering::SeqCst);
            self.0.in_flight.lock().unwrap().remove(&id);
        }
    }

    fn value(answer: &AnswerValue) -> exact_plan::Value {
        let AnswerValue::Bytes(bytes) = answer else {
            panic!("expected a value, got a table")
        };
        exact_plan::Value::from_bytes(bytes).unwrap()
    }

    #[test]
    fn two_hundred_requests_are_all_in_flight_at_once_on_one_client_and_closed_with_opening() {
        let pool = Arc::new(MockPoolState::default());
        let p = pool.clone();
        let make: Arc<MakeClient> = Arc::new(move || {
            p.created.fetch_add(1, Ordering::SeqCst);
            Ok(Arc::new(MockClient(p.clone())))
        });

        let (make_net, closes) = Network::new("net.fetch https://api.example.test", make).unwrap();
        #[derive(Default)]
        struct FanOut;
        impl exact_app::__private::App for FanOut {
            fn call(
                self: std::rc::Rc<Self>,
                source: &str,
                args: Vec<exact_app::__private::Value>,
                _: Vec<exact_app::__private::RawTable>,
            ) -> exact_app::__private::Answering {
                let source = source.to_owned();
                Box::pin(async move {
                    match source.as_str() {
                        "burst" => {
                            let n = match args.first() {
                                Some(exact_app::__private::Value::Number(n)) => *n as usize,
                                _ => 0,
                            };
                            let results = exact_app::join_all((0..n).map(|i| {
                                exact_app::http::get(format!("https://api.example.test/{i}"))
                                    .timeout(std::time::Duration::from_secs(5))
                                    .send()
                            }))
                            .await;
                            let mut ok = 0usize;
                            for r in results {
                                if r?.status == 200 {
                                    ok += 1;
                                }
                            }
                            Ok(exact_app::__private::Value::Number(ok as f64).into())
                        }
                        "big" => {
                            let reply = exact_app::http::get("https://api.example.test/big")
                                .no_timeout()
                                .send()
                                .await?;
                            Ok(exact_app::__private::Value::Number(reply.body.len() as f64).into())
                        }
                        "reopen" => {
                            exact_app::reopen();
                            Ok(exact_app::__private::Value::Unit.into())
                        }
                        _ => Err(exact_app::Error::code("E_UNKNOWN", source)),
                    }
                })
            }
        }
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        let lib = LIB.get_or_init(|| {
            exact_app::__private::library::<FanOut>(
                exact_app::__private::exports(&["burst", "big", "reopen"]),
                &[],
            )
        });
        let library = unsafe { Library::new(lib) }.unwrap();
        let carrier = Carrier::start(library, make_net);

        let (tx, rx) = mpsc::channel();
        carrier.ask(
            "burst",
            exact_plan::Value::list(vec![exact_plan::Value::Number(200.0)]).to_bytes(),
            Vec::new(),
            move |ans| {
                let _ = tx.send(ans);
            },
        );

        // Wait until all 200 requests are simultaneously in flight on ONE client!
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if pool.in_flight.lock().unwrap().len() == 200 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "only {} requests reached transport",
                pool.in_flight.lock().unwrap().len()
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.created.load(Ordering::SeqCst), 1);

        let pending = std::mem::take(&mut *pool.in_flight.lock().unwrap());
        assert_eq!(pending.len(), 200);
        for (_, (req, done)) in pending {
            assert!(
                matches!(req.timeout, HopTimeout::LimitMs(ms) if (4000..=5000).contains(&ms)),
                "unexpected timeout: {:?}",
                req.timeout
            );
            assert!(!req.writes);
            done(Ok(HopReply {
                status: 200,
                headers: Vec::new(),
                body: b"ok".to_vec(),
            }));
        }
        let ans = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(value(&ans), exact_plan::Value::Number(200.0));

        // Reply larger than 16 MiB succeeds on native hosts.
        let (tx2, rx2) = mpsc::channel();
        carrier.ask(
            "big",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |ans| {
                let _ = tx2.send(ans);
            },
        );
        let big_size = (16 << 20) + 4096;
        loop {
            if let Some((_, (req, done))) = pool.in_flight.lock().unwrap().pop_first() {
                assert_eq!(req.timeout, HopTimeout::None);
                done(Ok(HopReply {
                    status: 200,
                    headers: Vec::new(),
                    body: vec![b'z'; big_size],
                }));
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let ans = rx2
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(value(&ans), exact_plan::Value::Number(big_size as f64));

        // Reopening closes opening 1's client.
        let (tx3, rx3) = mpsc::channel();
        carrier.ask(
            "reopen",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |ans| {
                let _ = tx3.send(ans);
            },
        );
        rx3.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pool.dropped.load(Ordering::SeqCst) < 1 {
            assert!(
                std::time::Instant::now() < deadline,
                "client not dropped on reopen"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.dropped.load(Ordering::SeqCst), 1);

        drop(closes);
        carrier.close();
    }

    #[test]
    fn redirects_private_ips_and_spawned_session_work_are_enforced_without_relay() {
        let pool = Arc::new(MockPoolState::default());
        let p = pool.clone();
        let make: Arc<MakeClient> = Arc::new(move || {
            p.created.fetch_add(1, Ordering::SeqCst);
            Ok(Arc::new(MockClient(p.clone())))
        });
        let grants = "net.fetch https://a.example.test\nnet.fetch https://b.example.test\nnet.fetch https://169.254.169.254\nnet.fetch https://100.100.100.200";
        let (make_net, closes) = Network::new(grants, make).unwrap();

        #[derive(Default)]
        struct Cases;
        impl exact_app::__private::App for Cases {
            fn call(
                self: std::rc::Rc<Self>,
                source: &str,
                args: Vec<exact_app::__private::Value>,
                _: Vec<exact_app::__private::RawTable>,
            ) -> exact_app::__private::Answering {
                let source = source.to_owned();
                Box::pin(async move {
                    match source.as_str() {
                        "redirect_cross" => {
                            let r = exact_app::http::get("https://a.example.test/start")
                                .header("authorization", "Bearer secret")
                                .header("x-keep", "yes")
                                .send()
                                .await?;
                            Ok(exact_app::__private::Value::Text(
                                String::from_utf8_lossy(&r.body).into_owned(),
                            )
                            .into())
                        }
                        "redirect_denied" => {
                            let err = exact_app::http::get("https://a.example.test/escape")
                                .send()
                                .await
                                .err()
                                .expect("expected outside_grant");
                            Ok(exact_app::__private::Value::Text(said(err)).into())
                        }
                        "literal_ip" => {
                            let url = match args.first() {
                                Some(exact_app::__private::Value::Text(s)) => s.clone(),
                                _ => String::new(),
                            };
                            let err = exact_app::http::get(url)
                                .send()
                                .await
                                .err()
                                .expect("expected refused_address");
                            Ok(exact_app::__private::Value::Text(said(err)).into())
                        }
                        "spawn_bg" => {
                            exact_app::spawn(async {
                                let _ = exact_app::http::get("https://a.example.test/bg")
                                    .send()
                                    .await;
                            });
                            // Caller also starts a slow request that will be cancelled.
                            let _ = exact_app::http::get("https://a.example.test/fg")
                                .send()
                                .await?;
                            Ok(exact_app::__private::Value::Unit.into())
                        }
                        _ => Err(exact_app::Error::code("E_UNKNOWN", source)),
                    }
                })
            }
        }
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        let lib = LIB.get_or_init(|| {
            exact_app::__private::library::<Cases>(
                exact_app::__private::exports(&[
                    "redirect_cross",
                    "redirect_denied",
                    "literal_ip",
                    "spawn_bg",
                ]),
                &[],
            )
        });
        let library = unsafe { Library::new(lib) }.unwrap();
        let carrier = Carrier::start(library, make_net);

        let wait_hop = |pool: &Arc<MockPoolState>, expected_url: &str| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                {
                    let mut map = pool.in_flight.lock().unwrap();
                    if let Some((&id, _)) = map.iter().find(|(_, (r, _))| r.url == expected_url) {
                        return map.remove(&id).unwrap();
                    }
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "timed out waiting for hop {expected_url}"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };

        // 1. Cross-origin redirect strips Authorization but preserves x-keep on the same client.
        let (tx, rx) = mpsc::channel();
        let redirect_call = carrier.ask(
            "redirect_cross",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |a| {
                let _ = tx.send(a);
            },
        );
        let (hop1, done1) = wait_hop(&pool, "https://a.example.test/start");
        assert_eq!(hop1.tag, redirect_call);
        assert!(
            hop1.headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("authorization"))
        );
        done1(Ok(HopReply {
            status: 302,
            headers: vec![("location".into(), "https://b.example.test/final".into())],
            body: Vec::new(),
        }));
        let (hop2, done2) = wait_hop(&pool, "https://b.example.test/final");
        assert_eq!(hop2.tag, redirect_call);
        assert!(
            !hop2
                .headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("authorization"))
        );
        assert!(
            hop2.headers
                .iter()
                .any(|(k, v)| k == "x-keep" && v == "yes")
        );
        done2(Ok(HopReply {
            status: 200,
            headers: Vec::new(),
            body: b"arrived".to_vec(),
        }));
        let ans = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(value(&ans), exact_plan::Value::str("arrived"));

        // 2. Redirect to an ungranted origin fails with outside_grant without starting hop 2.
        let (tx, rx) = mpsc::channel();
        carrier.ask(
            "redirect_denied",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |a| {
                let _ = tx.send(a);
            },
        );
        let (_, done1) = wait_hop(&pool, "https://a.example.test/escape");
        done1(Ok(HopReply {
            status: 302,
            headers: vec![("location".into(), "https://evil.example.test/steal".into())],
            body: Vec::new(),
        }));
        let ans = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let val = value(&ans);
        assert!(
            val.text().starts_with("E_NETWORK:") && val.text().contains("outside grants"),
            "unexpected error: {}",
            val.text()
        );
        assert!(pool.in_flight.lock().unwrap().is_empty());

        // 3. Metadata IPs (even when granted) and ungranted private IPs are refused before transport.
        let rfc1918 = format!("https://{}/secret", std::net::Ipv4Addr::new(10, 0, 0, 5));
        for bad in [
            "https://169.254.169.254/latest",
            "https://100.100.100.200/latest",
            rfc1918.as_str(),
        ] {
            let (tx, rx) = mpsc::channel();
            carrier.ask(
                "literal_ip",
                exact_plan::Value::list(vec![exact_plan::Value::str(bad)]).to_bytes(),
                Vec::new(),
                move |a| {
                    let _ = tx.send(a);
                },
            );
            let ans = rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
                .unwrap();
            let val = value(&ans);
            assert!(
                val.text().starts_with("E_NETWORK:") && val.text().contains("outside grants"),
                "failed for {bad}: {}",
                val.text()
            );
            assert!(pool.in_flight.lock().unwrap().is_empty());
        }

        // 4. Spawned request (EXACT_SESSION) survives caller cancellation and cancels on close.
        let fg_call = carrier.ask(
            "spawn_bg",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            |_| {},
        );
        let (fg_hop, _fg_done) = wait_hop(&pool, "https://a.example.test/fg");
        assert_eq!(fg_hop.tag, fg_call);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !pool
            .in_flight
            .lock()
            .unwrap()
            .values()
            .any(|(r, _)| r.url == "https://a.example.test/bg" && r.tag == abi::SESSION)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "spawned request did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Cancelling the calling source cancels /fg, NOT /bg.
        carrier.drop_call(fg_call);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(
            pool.in_flight
                .lock()
                .unwrap()
                .values()
                .any(|(r, _)| r.url == "https://a.example.test/bg"),
            "spawned request was cancelled when its calling source was cancelled"
        );
        assert_eq!(pool.created.load(Ordering::SeqCst), 1);

        // Closing the library cancels the spawned request and drops the opening's pooled client.
        drop(closes);
        carrier.close();
        assert!(pool.in_flight.lock().unwrap().is_empty());
        assert_eq!(pool.dropped.load(Ordering::SeqCst), 1);
    }
}
