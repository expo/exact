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

/// Pull threads open at once across the process: two executors' full windows.
/// Body threads have their own bound, so open bodies never refuse an executor's
/// startup, which reserves its workers once for its whole life.
pub(super) const BODY_WORKERS: usize = 2 * OPEN_BODIES;

/// An executor's open bodies, and the pull threads they count against.
pub(super) struct Budget {
    pub(super) open: AtomicUsize,
    pub(super) workers: Arc<AtomicUsize>,
    /// Runs as an aborted read returns, before its place is let go.
    #[cfg(test)]
    pub(super) before_release: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Budget {
    pub(super) fn new(mode: WorkerBudget) -> Arc<Self> {
        let workers = match mode {
            WorkerBudget::Thread => {
                thread_local! {
                    static BUDGET: Arc<AtomicUsize> = Arc::default();
                }
                BUDGET.with(Arc::clone)
            }
            WorkerBudget::Process => {
                static BUDGET: std::sync::LazyLock<Arc<AtomicUsize>> =
                    std::sync::LazyLock::new(Arc::default);
                Arc::clone(&BUDGET)
            }
        };
        Arc::new(Self {
            open: AtomicUsize::new(0),
            workers,
            #[cfg(test)]
            before_release: Mutex::default(),
        })
    }
}

fn take(count: &AtomicUsize, maximum: usize) -> bool {
    count
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < maximum).then_some(n + 1)
        })
        .is_ok()
}

/// A body's place in its executor's window and its pull thread's slot.
pub(super) struct Place(Arc<Budget>);
impl Drop for Place {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::Release);
        self.0.workers.fetch_sub(1, Ordering::Release);
    }
}
pub(super) fn admit(shared: &Shared, request: &Request) -> Result<Option<Place>, Outcome> {
    if !eligible(request) {
        return Ok(None);
    }
    let budget = &shared.bodies;
    // The executor's own window first, so one that is full never takes the
    // process's last pull thread from another.
    if !take(&budget.open, OPEN_BODIES) {
        return Err(failed(
            FailureKind::Refused,
            "too many open fetch response bodies",
        ));
    }
    // Reserve before opening the socket so an admitted body can always start its reader.
    if !take(&budget.workers, BODY_WORKERS) {
        budget.open.fetch_sub(1, Ordering::Release);
        return Err(failed(
            FailureKind::Refused,
            "no native worker available for a fetch body",
        ));
    }
    Ok(Some(Place(budget.clone())))
}

struct Reader {
    body: Mutex<(Body, Option<cache::StreamStore>)>,
    control: AbortController,
    // Let go with the reader, or as a read returns after an abort: a retired
    // executor never delivers that read, so the JS side may hold the body forever.
    place: Mutex<Option<Place>>,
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
        let outcome = self.pull(mode);
        if self.control.signal().aborted() {
            let place = self.place.lock().unwrap().take();
            #[cfg(test)]
            if let Some(Place(budget)) = &place {
                let before = budget.before_release.lock().unwrap().take();
                if let Some(before) = before {
                    before();
                }
            }
            drop(place);
        }
        outcome
    }
    fn cancel(&self) {
        self.control.abort();
    }
}

impl Reader {
    fn pull(&self, mode: PullMode) -> Outcome {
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
            place: Mutex::new(Some(place)),
            deadline,
        }),
    ))
}
