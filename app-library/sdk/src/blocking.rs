//! Per-opening blocking worker pool so native file I/O and CPU work never stall the library's
//! turn thread (LLP 1279 step 5, P12).
//!
//! No process-wide global pool: workers belong to the open library and are joined when it closes.
//! On `wasm32`, runs inline so cross-platform code compiles unchanged.

#[cfg(target_arch = "wasm32")]
use crate::Error;
#[cfg(target_arch = "wasm32")]
use std::future::Future;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use crate::{runtime, Error};
    use std::any::Any;
    use std::collections::VecDeque;
    use std::future::{poll_fn, Future};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::{Arc, Condvar, Mutex};
    use std::task::{Poll, Waker};
    use std::thread::JoinHandle;

    const MAX_WORKERS: usize = 4;

    type Job = Box<dyn FnOnce() + Send + 'static>;

    struct Queue {
        jobs: VecDeque<Job>,
        closed: bool,
        idle: usize,
    }

    pub(crate) struct Pool {
        queue: Arc<(Mutex<Queue>, Condvar)>,
        threads: Vec<JoinHandle<()>>,
    }

    impl Pool {
        pub(crate) fn new() -> Self {
            Self {
                queue: Arc::new((
                    Mutex::new(Queue {
                        jobs: VecDeque::new(),
                        closed: false,
                        idle: 0,
                    }),
                    Condvar::new(),
                )),
                threads: Vec::new(),
            }
        }

        pub(crate) fn submit(&mut self, job: Job) -> Result<(), std::io::Error> {
            let (lock, cv) = &*self.queue;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            let need_worker = q.idle == 0 && self.threads.len() < MAX_WORKERS;
            q.jobs.push_back(job);
            drop(q);
            if need_worker {
                let shared = self.queue.clone();
                let handle = std::thread::Builder::new()
                    .name("exact-blocking".into())
                    .spawn(move || worker_loop(shared))?;
                self.threads.push(handle);
            }
            cv.notify_one();
            Ok(())
        }

        pub(crate) fn shutdown(mut self) {
            let (lock, cv) = &*self.queue;
            {
                let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                q.closed = true;
            }
            cv.notify_all();
            for handle in self.threads.drain(..) {
                let _ = handle.join();
            }
        }
    }

    fn worker_loop(shared: Arc<(Mutex<Queue>, Condvar)>) {
        let (lock, cv) = &*shared;
        loop {
            let job = {
                let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(job) = q.jobs.pop_front() {
                        break Some(job);
                    }
                    if q.closed {
                        break None;
                    }
                    q.idle += 1;
                    q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
                    q.idle -= 1;
                }
            };
            let Some(job) = job else { break };
            job();
        }
    }

    fn panic_message(payload: &(dyn Any + Send)) -> String {
        payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "blocking task panicked".into())
    }

    pub fn blocking<T: Send + 'static>(
        work: impl FnOnce() -> T + Send + 'static,
    ) -> impl Future<Output = Result<T, Error>> {
        let result = Arc::new(Mutex::new(None));
        let waker = Arc::new(Mutex::new(None::<Waker>));
        let (out_slot, wake_slot) = (result.clone(), waker.clone());
        let job: Job = Box::new(move || {
            let done = catch_unwind(AssertUnwindSafe(work));
            *out_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
            if let Some(w) = wake_slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                w.wake();
            }
        });
        let submitted = runtime::current(|rt| rt.submit_blocking(job));
        async move {
            submitted.map_err(|e| Error::code("E_THREAD", e.to_string()))?;
            let done = poll_fn(|cx| {
                *waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(cx.waker().clone());
                let taken = result.lock().unwrap_or_else(|e| e.into_inner()).take();
                taken.map_or(Poll::Pending, Poll::Ready)
            })
            .await;
            done.map_err(|p| Error::code("E_PANIC", panic_message(&*p)))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::blocking;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::Pool;

/// Runs `work` off the turn thread on native hosts (inline on `wasm32`) and wakes the turn on
/// completion.
#[cfg(target_arch = "wasm32")]
pub fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, Error>> {
    let out = work();
    async move { Ok(out) }
}
