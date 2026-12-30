//! Requests of the app's libraries, with the grants, redirects and address checks of `exact:http`.
use exact_library_carrier::{abi, Replies, Reply, Request, Services, Table, Token};
use exact_service_authority::CapSecSession;
use exact_service_http::{CarrierError, ExactHttpCarrier, HttpCalls, HttpTransport};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, Weak},
};

/// The checks block their thread until the reply is complete. A request above this number waits.
const AT_ONCE: usize = 16;

/// Gives the host's own way to send, which a dropped handle cancels.
pub type MakeTransport =
    dyn Fn(Weak<HttpCalls<()>>) -> Result<Arc<dyn HttpTransport>, String> + Send + Sync;

/// As [`MakeTransport`], also passing the [`Token`] of the request (whose `call_id` identifies
/// the calling source invocation).
pub type MakeTokenTransport =
    dyn Fn(Weak<HttpCalls<()>>, Token) -> Result<Arc<dyn HttpTransport>, String> + Send + Sync;

pub struct Network(Arc<Shared>);

struct Shared {
    session: CapSecSession,
    transport: Arc<MakeTokenTransport>,
    replies: Replies,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    closed: bool,
    waiting: VecDeque<(Token, Request)>,
    /// Dropping an entry cancels its request.
    wanted: BTreeMap<Token, Arc<HttpCalls<()>>>,
    threads: usize,
}

/// Ends the requests as the session closes. The library's own thread can still be in a turn, and
/// sends nothing more after this.
pub struct Closes(Arc<Mutex<State>>);

impl Drop for Closes {
    fn drop(&mut self) {
        let mut state = self.0.lock().unwrap();
        state.closed = true;
        state.waiting.clear();
        let wanted = std::mem::take(&mut state.wanted);
        drop(state);
        wanted.values().for_each(end);
    }
}

/// Cancels the request. Its thread can hold the handle for a moment, and must not start it then.
fn end(call: &Arc<HttpCalls<()>>) {
    call.retain(|()| false);
}

impl Network {
    pub fn new(
        grants: &str,
        transport: Arc<MakeTransport>,
    ) -> Result<(impl FnOnce(Replies) -> Self, Closes), String> {
        Self::with_token(grants, Arc::new(move |call, _| transport(call)))
    }

    pub fn with_token(
        grants: &str,
        transport: Arc<MakeTokenTransport>,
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
                transport,
                replies,
                state,
            }))
        };
        Ok((network, closes))
    }
}

impl Services for Network {
    fn send(&mut self, token: Token, request: Request) {
        let call = HttpCalls::default();
        call.issue(0, ());
        let mut state = self.0.state.lock().unwrap();
        if state.closed {
            return;
        }
        state.wanted.insert(token, Arc::new(call));
        state.waiting.push_back((token, request));
        if state.threads == AT_ONCE {
            return;
        }
        let shared = self.0.clone();
        let thread = std::thread::Builder::new().name("exact-library-http".into());
        // Without a new thread, one that runs takes the request.
        if thread.spawn(move || shared.run()).is_ok() {
            state.threads += 1;
        } else if state.threads == 0 {
            state.waiting.pop_back();
            state.wanted.remove(&token);
            self.0
                .replies
                .give(token, Err("no thread for the request".into()));
        }
    }

    fn stop(&mut self, token: Token) {
        let stopped = self.0.state.lock().unwrap().wanted.remove(&token);
        stopped.iter().for_each(end);
    }
}

impl Shared {
    fn run(&self) {
        loop {
            let mut state = self.state.lock().unwrap();
            let Some((token, request)) = state.waiting.pop_front() else {
                state.threads -= 1;
                return;
            };
            let Some(call) = state.wanted.get(&token).map(Arc::downgrade) else {
                continue;
            };
            drop(state);
            let reply = self.fetch(&call, token, request);
            let wanted = self.state.lock().unwrap().wanted.remove(&token);
            if wanted.is_some() {
                self.replies.give(token, reply);
            }
        }
    }

    fn fetch(
        &self,
        call: &Weak<HttpCalls<()>>,
        token: Token,
        request: Request,
    ) -> Result<Reply, String> {
        let sender = (self.transport)(call.clone(), token)?;
        let body = request
            .body
            .map_or_else(Vec::new, |body| body.bytes().to_vec());
        ExactHttpCarrier::new(self.session.clone(), sender)
            .fetch(
                exact_grants::policy::APP_PRINCIPAL,
                &request.url,
                &request.method,
                request.headers,
                body,
                // A turn takes no more than this.
                abi::limit::BYTES,
            )
            .map(|reply| Reply {
                status: reply.status,
                headers: reply.headers,
                body: Table::new(&reply.body),
            })
            .map_err(|why| match why {
                CarrierError::Denied(denial) => format!(
                    "{} is outside grants in app.json: {}",
                    request.url, denial.operation_summary
                ),
                CarrierError::InvalidInput(why)
                | CarrierError::HeapBudgetExceeded(why)
                | CarrierError::Transport(why) => why,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_that_was_ended_does_not_start() {
        let call = Arc::new(HttpCalls::default());
        call.issue(0, ());
        // Its thread is between finding the call and starting it.
        let held = call.clone();
        end(&call);
        drop(call);
        let started = HttpCalls::start(&Arc::downgrade(&held), || (), |()| panic!("it started"));
        assert!(started.is_err());
    }
}
