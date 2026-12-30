//! Event-driven HTTP exchange state machine and pooled asynchronous client trait for compiled app
//! code (LLP 1279, LLP 1279.000 D4). Shares header validation, grant admission, literal private-IP
//! blocking, cross-origin credential stripping, and manual redirect rules with
//! [`crate::ExactHttpCarrier`] (P11).

use crate::{
    address::check_host_without_dns, apply_redirect, check_request_headers, header_bytes,
    prepare_hop_admission, reply_too_large, CarrierError, HttpResponse,
};
use exact_grants::{HttpMethod, Origin};
use exact_service_authority::{BudgetLease, CapSecSession};
use std::time::{Duration, Instant};

/// How long one HTTP hop may wait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HopTimeout {
    /// End only silence (no bytes moving for the platform idle default), not a long transfer.
    #[default]
    Idle,
    /// No time limit.
    None,
    /// End the hop after at most this many milliseconds in all.
    LimitMs(u64),
}

/// One non-redirecting HTTP hop handed to an [`AsyncHttpClient`].
#[derive(Clone, Debug)]
pub struct HopRequest {
    pub url: String,
    pub origin: Origin,
    pub method: HttpMethod,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timeout: HopTimeout,
    /// True for every method other than `GET` and `HEAD`; the client must send it at most once and
    /// must not automatically retry after a dropped connection.
    pub writes: bool,
    /// Caller-chosen tag passed through untouched across every hop, including redirects.
    pub tag: u64,
}

/// Raw non-redirected HTTP response delivered by an [`AsyncHttpClient`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HopReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Completion callback invoked at most once when a hop finishes or fails.
pub type OnHopDone = Box<dyn FnOnce(Result<HopReply, String>) + Send>;

/// One library opening's pooled asynchronous HTTP client (P12: no process-wide state).
///
/// Dropping the client cancels all in-flight hops and closes its connection pool. Implementations
/// must not follow HTTP redirects internally and must not retry a write (`req.writes`) after a
/// dropped connection.
pub trait AsyncHttpClient: Send + Sync {
    /// Start one non-redirecting hop identified by `id` (unique within this client) without
    /// blocking on network I/O. Calls `done` at most once from any thread unless cancelled first.
    fn start(&self, id: u64, req: HopRequest, done: OnHopDone);

    /// Cancel an in-flight hop previously started with `id`. Safe if `id` already finished.
    fn cancel(&self, id: u64);
}

/// One admitted hop awaiting its transport reply while holding its budget lease.
pub struct AdmittedHop {
    pub request: HopRequest,
    lease: BudgetLease,
}

/// Result of feeding a hop's raw response back into [`HttpExchange`].
pub enum HopOutcome {
    Complete(HttpResponse),
    Redirect,
}

/// Non-blocking state machine for one logical HTTP request across manual redirects.
pub struct HttpExchange {
    session: CapSecSession,
    principal: String,
    epoch: u64,
    url: String,
    method: HttpMethod,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    max_bytes: Option<usize>,
    timeout: HopTimeout,
    deadline: Option<Instant>,
    prev_origin: Option<Origin>,
    hop: usize,
    tag: u64,
}

impl HttpExchange {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session: CapSecSession,
        principal: impl Into<String>,
        url: impl Into<String>,
        method_str: &str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        max_bytes: Option<usize>,
        timeout: HopTimeout,
    ) -> Result<Self, CarrierError> {
        check_request_headers(&headers)?;
        let method = HttpMethod::parse(method_str).ok_or_else(|| {
            CarrierError::InvalidInput(format!("unsupported HTTP method `{method_str}`"))
        })?;
        let deadline = match timeout {
            HopTimeout::LimitMs(ms) => Some(Instant::now() + Duration::from_millis(ms)),
            HopTimeout::Idle | HopTimeout::None => None,
        };
        let epoch = session.session_epoch();
        Ok(Self {
            session,
            principal: principal.into(),
            epoch,
            url: url.into(),
            method,
            headers,
            body,
            max_bytes,
            timeout,
            deadline,
            prev_origin: None,
            hop: 0,
            tag: 0,
        })
    }

    /// Attaches a caller-chosen tag carried through every [`HopRequest`], including redirects.
    pub fn with_tag(mut self, tag: u64) -> Self {
        self.tag = tag;
        self
    }

    /// Admit the next hop against grants, cross-origin credential stripping, local-network
    /// redirect boundaries, and zero-relay private/metadata literal-IP checks.
    pub fn next_hop(&mut self) -> Result<AdmittedHop, CarrierError> {
        let timeout = match self.deadline {
            Some(_) if self.hop == 0 => self.timeout,
            Some(deadline) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(CarrierError::Transport("The request timed out.".into()));
                }
                let ms = remaining.as_millis().clamp(1, u128::from(u64::MAX)) as u64;
                HopTimeout::LimitMs(ms)
            }
            None => self.timeout,
        };
        let (origin, normalized_url, lease) = prepare_hop_admission(
            &self.session,
            &self.principal,
            self.epoch,
            &self.url,
            self.method,
            &mut self.headers,
            self.body.len(),
            0,
            self.max_bytes,
            self.prev_origin.as_ref(),
        )?;
        check_host_without_dns(&self.session, &self.principal, &origin, self.method)?;
        let writes = !matches!(self.method, HttpMethod::Get | HttpMethod::Head);
        let request = HopRequest {
            url: normalized_url,
            origin,
            method: self.method,
            headers: self.headers.clone(),
            body: self.body.clone(),
            timeout,
            writes,
            tag: self.tag,
        };
        Ok(AdmittedHop { request, lease })
    }

    /// Account for a completed hop reply and decide whether to finish or follow a redirect.
    pub fn finish_hop(
        &mut self,
        admitted: AdmittedHop,
        reply: HopReply,
    ) -> Result<HopOutcome, CarrierError> {
        let total = header_bytes(&reply.headers)
            .saturating_add(3)
            .saturating_add(reply.body.len());
        if let Some(max) = self.max_bytes {
            if total > max {
                return Err(CarrierError::HeapBudgetExceeded(reply_too_large(max)));
            }
        }
        self.session
            .debit_response_bytes(&admitted.lease, total as u64)
            .map_err(CarrierError::Denied)?;
        if let Some((next_url, _)) = apply_redirect(
            self.hop,
            reply.status,
            &reply.headers,
            &admitted.request.url,
            &mut self.method,
            &mut self.headers,
            &mut self.body,
        )? {
            self.hop += 1;
            self.prev_origin = Some(admitted.request.origin);
            self.url = next_url;
            return Ok(HopOutcome::Redirect);
        }
        Ok(HopOutcome::Complete(HttpResponse {
            status: reply.status,
            headers: reply.headers,
            body: reply.body,
        }))
    }

    /// Map a transport failure while still reporting session revocation first.
    pub fn fail_hop(&self, admitted: AdmittedHop, error: String) -> CarrierError {
        if let Err(denial) = self.session.debit_response_bytes(&admitted.lease, 0) {
            return CarrierError::Denied(denial);
        }
        CarrierError::Transport(error)
    }
}
