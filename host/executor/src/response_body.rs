//! Hand an ordinary TypeScript fetch its head while the transport still owns the bytes.
use super::*;
use exact_runner::response_body::{BodyDelivery, BodyReader, PullMode};
use ibex2::stdlib::fetch::{Body, StreamingResponse};

pub(super) fn eligible(r: &Request) -> bool {
    r.fetch.is_some()
        && r.is_plain_http()
        && r.method.eq_ignore_ascii_case("GET")
        && r.preload.is_none()
        && !r.prefetch
        && !r.held
}

// Completed headers can wait through a whole HTTP admission window before JS
// gets its next turn. Long-lived subscriptions have their own smaller limit.
pub(super) const OPEN_BODIES: usize = super::asynch::IN_FLIGHT;

pub(super) struct Place {
    readers: Arc<AtomicUsize>,
    // The reader and its pull thread share this place until both have let go.
    _worker: WorkerSlot,
}
impl Drop for Place {
    fn drop(&mut self) {
        self.readers.fetch_sub(1, Ordering::Release);
    }
}
pub(super) fn admit(shared: &Shared, request: &Request) -> Result<Option<Place>, Outcome> {
    if !eligible(request) {
        return Ok(None);
    }
    // Reserve before opening the socket so an admitted body can always start its reader.
    reserve_workers(&shared.worker_budget, 1).map_err(|_| {
        failed(
            FailureKind::Refused,
            "no native worker available for a fetch body",
        )
    })?;
    let worker = WorkerSlot(shared.worker_budget.clone());
    shared
        .body_readers
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < OPEN_BODIES).then_some(n + 1)
        })
        .map(|_| {
            Some(Place {
                readers: shared.body_readers.clone(),
                _worker: worker,
            })
        })
        .map_err(|_| failed(FailureKind::Refused, "too many open fetch response bodies"))
}

struct Reader {
    body: Mutex<(Body, Option<cache::StreamStore>)>,
    control: AbortController,
    _place: Place,
    deadline: Option<Deadline>,
    _retiring: ibex2::stdlib::abort::AbortRegistration,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.control.abort();
    }
}
impl BodyReader for Reader {
    fn read(&self, mode: PullMode) -> Outcome {
        let mut bytes = Vec::new();
        let mut body = self.body.lock().unwrap();
        loop {
            let used = bytes.len();
            bytes.resize((used + 16 * 1024).min(mode.max_bytes() as usize), 0);
            match body.0.read(&mut bytes[used..]) {
                Ok(n) => {
                    bytes.truncate(used + n);
                    if n == 0 {
                        if let Some(store) = body.1.take() {
                            if !self.control.signal().aborted() {
                                store.finish();
                            }
                        }
                        break;
                    }
                    if let Some(store) = &mut body.1 {
                        store.append(&bytes[used..]);
                    }
                    if mode == PullMode::Available || bytes.len() == mode.max_bytes() as usize {
                        break;
                    }
                }
                Err(_) if self.deadline.as_ref().is_some_and(Deadline::passed) => {
                    return failed(FailureKind::Timeout, "the response body timed out");
                }
                Err(e) if e == ibex2::stdlib::fetch::over_limit(MAX_BODY) => {
                    return failed(FailureKind::Refused, "HTTP response exceeds limit");
                }
                Err(e) => return fetch_failure(e, &self.control),
            }
        }
        Outcome::FetchBody(BodyDelivery::Chunk(bytes))
    }
    fn cancel(&self) {
        self.control.abort();
    }
}

pub(super) fn open(
    place: Place,
    r: StreamingResponse,
    job: (&Arc<Shared>, u64, RequestClass),
    abort: &AbortController,
    deadline: Option<Deadline>,
) -> Outcome {
    let head = Response {
        status: r.status,
        headers: r.headers.entries().to_vec(),
        body: Vec::new(),
    };
    let shared = job.0;
    let store = cache::StreamStore::begin(shared, job.1, &head, r.redirected);
    Outcome::FetchBody(BodyDelivery::Head(
        head,
        Arc::new(Reader {
            _retiring: shared.abort.signal().register({
                let control = abort.clone();
                move || control.abort()
            }),
            body: Mutex::new((r.body, store)),
            control: abort.clone(),
            _place: place,
            deadline,
        }),
    ))
}
