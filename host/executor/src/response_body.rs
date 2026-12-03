//! Hand an ordinary TypeScript fetch its head while the transport still owns the bytes.
use super::*;
use exact_runner::response_body::{BodyDelivery, BodyReader, CHUNK_BYTES};
use ibex2::stdlib::fetch::{Body, StreamingResponse};

pub(super) fn eligible(r: &Request) -> bool {
    r.fetch.is_some()
        && r.is_plain_http()
        && r.method.eq_ignore_ascii_case("GET")
        && r.preload.is_none()
        && !r.prefetch
        && !r.held
}

pub(super) fn reserve(shared: &Shared, r: &StreamingResponse) -> bool {
    !matches!(r.status, 204 | 205 | 304)
        && shared
            .body_readers
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < STREAMS).then_some(n + 1)
            })
            .is_ok()
}

struct Reader {
    body: Mutex<(Body, Option<cache::StreamStore>)>,
    control: AbortController,
    count: Arc<AtomicUsize>,
    deadline: Option<Deadline>,
    _retiring: ibex2::stdlib::abort::AbortRegistration,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.control.abort();
        self.count.fetch_sub(1, Ordering::Release);
    }
}
impl BodyReader for Reader {
    fn read(&self) -> Outcome {
        let mut bytes = vec![0; CHUNK_BYTES as usize];
        let mut body = self.body.lock().unwrap();
        match body.0.read(&mut bytes) {
            Ok(n) => {
                bytes.truncate(n);
                if n == 0 {
                    if let Some(store) = body.1.take() {
                        if !self.control.signal().aborted() {
                            store.finish();
                        }
                    }
                } else if let Some(store) = &mut body.1 {
                    store.append(&bytes);
                }
                Outcome::FetchBody(BodyDelivery::Chunk(bytes))
            }
            Err(_) if self.deadline.as_ref().is_some_and(Deadline::passed) => {
                failed(FailureKind::Timeout, "the response body timed out")
            }
            Err(e) if e == ibex2::stdlib::fetch::over_limit(MAX_BODY) => {
                failed(FailureKind::Refused, "HTTP response exceeds limit")
            }
            Err(e) => fetch_failure(e, &self.control),
        }
    }
    fn cancel(&self) {
        self.control.abort();
    }
}

pub(super) fn open(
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
            count: shared.body_readers.clone(),
            deadline,
        }),
    ))
}
