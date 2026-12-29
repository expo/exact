use crate::{abi, http::Reply, Answering, App, Error, Table, Value};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    future::{poll_fn, Future},
    panic::{catch_unwind, AssertUnwindSafe},
    rc::Rc,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    task::{Context, Poll, Wake, Waker},
    thread::JoinHandle,
};

thread_local! {
    /// The runtime whose turn this thread runs. Exact keeps one thread for each library in a session.
    static CURRENT: RefCell<Option<Rc<Runtime>>> = const { RefCell::new(None) };
}

pub(crate) fn current<T>(with: impl FnOnce(&Runtime) -> T) -> T {
    let runtime = CURRENT.with_borrow(Clone::clone);
    with(&runtime.expect("only the code of a source can do this, on the library's thread"))
}

/// What other threads can reach.
struct Shared {
    host: abi::Host,
    state: Mutex<State>,
    released: Condvar,
}

#[derive(Default)]
struct State {
    ready: BTreeSet<u64>,
    release: Vec<u64>,
    /// How many tables this library holds.
    held: usize,
}

// SAFETY: Exact lets any thread call `wake` with this context at any time.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn wake(&self) {
        // SAFETY: Exact's own function, with its own context.
        unsafe { (self.host.wake)(self.host.context, self.host.opening) }
    }
}

/// Holds a kept table until it is dropped.
pub(crate) struct Hold {
    shared: Arc<Shared>,
    handle: u64,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        state.release.push(self.handle);
        state.held -= 1;
        self.shared.released.notify_all();
        drop(state);
        self.shared.wake();
    }
}

struct Ready {
    shared: Arc<Shared>,
    call: u64,
}

impl Wake for Ready {
    fn wake(self: Arc<Self>) {
        self.shared.state().ready.insert(self.call);
        self.shared.wake();
    }
}

/// A result that a later turn brings.
struct Slot<T>(Rc<RefCell<(Option<T>, Option<Waker>)>>);

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Slot<T> {
    fn new() -> Self {
        Self(Rc::new(RefCell::new((None, None))))
    }

    fn give(self, value: T) {
        let mut slot = self.0.borrow_mut();
        slot.0 = Some(value);
        if let Some(waker) = slot.1.take() {
            waker.wake();
        }
    }

    async fn wait(self) -> T {
        poll_fn(|context| {
            let mut slot = self.0.borrow_mut();
            match slot.0.take() {
                Some(value) => Poll::Ready(value),
                None => {
                    slot.1 = Some(context.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

pub(crate) struct Runtime {
    shared: Arc<Shared>,
    records: RefCell<Vec<Value>>,
    bodies: RefCell<Vec<Vec<u8>>>,
    turn: Cell<u64>,
    call: Cell<u64>,
    requests: Cell<u64>,
    replies: RefCell<BTreeMap<u64, Slot<Result<Reply, String>>>>,
    keeping: RefCell<BTreeMap<u64, Vec<Slot<Option<Hold>>>>>,
    threads: RefCell<Vec<JoinHandle<()>>>,
}

impl Runtime {
    pub fn work(&self, kind: u8, fields: impl IntoIterator<Item = Value>) {
        let kind = Value::Number(f64::from(kind));
        let record = [kind].into_iter().chain(fields).collect();
        self.records.borrow_mut().push(Value::List(record));
    }

    pub fn turn(&self) -> u64 {
        self.turn.get()
    }

    /// The call whose code runs now.
    pub fn call(&self) -> u64 {
        self.call.get()
    }

    pub fn view(&self, body: Vec<u8>) -> Value {
        let mut bodies = self.bodies.borrow_mut();
        bodies.push(body);
        Value::Number(bodies.len() as f64 - 1.0)
    }

    pub fn request(&self) -> (u64, impl Future<Output = Result<Reply, String>>) {
        let number = self.requests.get() + 1;
        self.requests.set(number);
        let slot = Slot::new();
        self.replies.borrow_mut().insert(number, slot.clone());
        (number, slot.wait())
    }

    pub fn keep(&self, handle: u64) -> impl Future<Output = Option<Hold>> {
        let slot = Slot::new();
        let mut keeping = self.keeping.borrow_mut();
        keeping.entry(handle).or_default().push(slot.clone());
        slot.wait()
    }
}

/// Runs `work` on another thread, and gives its result. The library waits for the thread before it
/// closes.
pub fn thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, Error>> {
    let result = Arc::new(Mutex::new(None));
    let waker = Arc::new(Mutex::new(None::<Waker>));
    let (given, woken) = (result.clone(), waker.clone());
    let started = std::thread::Builder::new().spawn(move || {
        let done = catch_unwind(AssertUnwindSafe(work));
        *given.lock().expect("no code of the app holds it") = Some(done);
        if let Some(waker) = woken.lock().expect("no code of the app holds it").take() {
            waker.wake();
        }
    });
    let started = started.map(|thread| {
        current(|runtime| runtime.threads.borrow_mut().push(thread));
    });
    async move {
        started.map_err(|error| Error::code("E_THREAD", error.to_string()))?;
        let done = poll_fn(|context| {
            // The order matters: a thread that ends in between finds the waker.
            *waker.lock().expect("no code of the app holds it") = Some(context.waker().clone());
            let done = result.lock().expect("no code of the app holds it").take();
            done.map_or(Poll::Pending, Poll::Ready)
        });
        done.await
            .map_err(|panic| Error::code("E_PANIC", said(&*panic)))
    }
}

fn said(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
    text.or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "it panicked".into())
}

/// The work of a turn, whose addresses are good until Exact gives it back.
struct Out {
    records: Vec<u8>,
    _bodies: Vec<Vec<u8>>,
    views: Vec<abi::View>,
}

/// One open library.
struct Open<A> {
    app: Option<Rc<A>>,
    calls: BTreeMap<u64, Answering>,
    runtime: Rc<Runtime>,
    out: Option<Out>,
}

/// The table of an app's library. The build generates `exports` and `functions`.
pub const fn library<A: App>(
    exports: &'static [u8],
    functions: &'static [Function],
) -> abi::Library {
    abi::Library {
        version: abi::VERSION,
        size: size_of::<abi::Library>() as u32,
        exports: abi::Bytes {
            data: exports.as_ptr(),
            length: exports.len(),
        },
        functions: functions.as_ptr().cast(),
        open: open::<A>,
        turn: turn::<A>,
        release: release::<A>,
        close: close::<A>,
    }
}

/// The address of a direct function.
#[repr(transparent)]
pub struct Function(pub *const c_void);

// SAFETY: it is the address of code.
unsafe impl Sync for Function {}

unsafe extern "C" fn open<A: App>(host: *const abi::Host) -> *mut c_void {
    // SAFETY: `host` is valid during this call.
    let host = unsafe { *host };
    let runtime = Runtime {
        shared: Arc::new(Shared {
            host,
            state: Mutex::default(),
            released: Condvar::new(),
        }),
        records: RefCell::default(),
        bodies: RefCell::default(),
        turn: Cell::default(),
        call: Cell::default(),
        requests: Cell::default(),
        replies: RefCell::default(),
        keeping: RefCell::default(),
        threads: RefCell::default(),
    };
    let open: Open<A> = Open {
        app: None,
        calls: BTreeMap::new(),
        runtime: Rc::new(runtime),
        out: None,
    };
    Box::into_raw(Box::new(open)).cast()
}

unsafe extern "C" fn turn<A: App>(
    app: *mut c_void,
    events: *const abi::Batch,
    work: *mut abi::Batch,
) -> i32 {
    // SAFETY: `app` is what `open` returned, on the one thread that uses it, and both batches are
    // valid during this call.
    let (open, events, work) = unsafe { (&mut *app.cast::<Open<A>>(), &*events, &mut *work) };
    CURRENT.set(Some(open.runtime.clone()));
    let ran = catch_unwind(AssertUnwindSafe(|| open.run(events)));
    CURRENT.set(None);
    match ran {
        Ok(Some(batch)) => {
            *work = batch;
            0
        }
        Ok(None) => 2,
        Err(_) => 1,
    }
}

unsafe extern "C" fn release<A: App>(app: *mut c_void) {
    // SAFETY: as for `turn`.
    unsafe { (*app.cast::<Open<A>>()).out = None };
}

unsafe extern "C" fn close<A: App>(app: *mut c_void) {
    // SAFETY: as for `turn`, and Exact does not use `app` again.
    let mut open = unsafe { Box::from_raw(app.cast::<Open<A>>()) };
    let runtime = open.runtime.clone();
    CURRENT.set(Some(runtime.clone()));
    // A panic in the app's own `drop` must not leave a thread behind.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        open.calls.clear();
        open.app = None;
    }));
    drop(open);
    CURRENT.set(None);
    runtime.keeping.take();
    for thread in runtime.threads.take() {
        let _ = thread.join();
    }
    // A thread that the app started by itself can still read a kept table.
    let mut state = runtime.shared.state();
    while state.held > 0 {
        let waited = runtime.shared.released.wait(state);
        state = waited.unwrap_or_else(|held| held.into_inner());
    }
}

impl<A: App> Open<A> {
    fn run(&mut self, events: &abi::Batch) -> Option<abi::Batch> {
        let runtime = self.runtime.clone();
        runtime.turn.set(runtime.turn.get() + 1);
        // SAFETY: Exact's batch, which is valid during the turn.
        let (records, views) = unsafe {
            (
                std::slice::from_raw_parts(events.records.data, events.records.length),
                match events.view_count {
                    0 => &[],
                    count => std::slice::from_raw_parts(events.views, count),
                },
            )
        };
        let Value::List(records) = Value::decode(records)? else {
            return None;
        };
        for record in records {
            let Value::List(fields) = record else {
                return None;
            };
            self.hear(fields, views)?;
        }
        loop {
            let ready = std::mem::take(&mut runtime.shared.state().ready);
            if ready.is_empty() {
                break;
            }
            for call in ready {
                self.poll(call);
            }
        }
        for thread in runtime
            .threads
            .borrow_mut()
            .extract_if(.., |t| t.is_finished())
        {
            let _ = thread.join();
        }
        for handle in std::mem::take(&mut runtime.shared.state().release) {
            runtime.work(abi::work::RELEASE, [Value::Number(handle as f64)]);
        }
        Some(self.out())
    }

    fn hear(&mut self, fields: Vec<Value>, views: &[abi::View]) -> Option<()> {
        let runtime = &self.runtime;
        let mut fields = fields.into_iter();
        let mut next = || fields.next();
        let kind = u8::try_from(next()?.whole()?).ok()?;
        match kind {
            abi::event::OPENED => self.app = Some(Rc::new(A::open(next()? == Value::Bool(true)))),
            abi::event::CALL => {
                let (id, source) = (next()?.whole()?, next()?);
                let (Value::List(args), Value::List(places)) = (next()?, next()?) else {
                    return None;
                };
                let table = |place: &Value| {
                    let view = views.get(place.whole()? as usize)?;
                    Some(Table {
                        turn: runtime.turn(),
                        handle: view.handle,
                        bytes: view.bytes,
                    })
                };
                let tables = places.iter().map(table).collect::<Option<_>>()?;
                runtime.call.set(id);
                let call = self.app.clone()?.call(source.text()?, args, tables);
                self.calls.insert(id, call);
                runtime.shared.state().ready.insert(id);
            }
            abi::event::DROPPED => {
                self.calls.remove(&next()?.whole()?);
            }
            abi::event::REPLY => {
                let (request, status) = (next()?.whole()?, next()?.whole()?);
                let body = views.get(next()?.whole()? as usize)?.bytes;
                // SAFETY: Exact's view, which is valid during the turn.
                let body = match body.length {
                    0 => Vec::new(),
                    length => unsafe { std::slice::from_raw_parts(body.data, length) }.to_vec(),
                };
                if let Some(slot) = runtime.replies.borrow_mut().remove(&request) {
                    let status = u16::try_from(status).ok()?;
                    slot.give(Ok(Reply { status, body }));
                }
            }
            abi::event::REPLY_FAILED => {
                let request = next()?.whole()?;
                let reason = next()?.text()?.to_owned();
                if let Some(slot) = runtime.replies.borrow_mut().remove(&request) {
                    slot.give(Err(reason));
                }
            }
            abi::event::KEPT => {
                let handle = next()?.whole()?;
                let kept = next()? == Value::Bool(true);
                let slot = runtime.keeping.borrow_mut().get_mut(&handle)?.pop()?;
                runtime.shared.state().held += usize::from(kept);
                slot.give(kept.then(|| Hold {
                    shared: runtime.shared.clone(),
                    handle,
                }));
            }
            _ => return None,
        }
        Some(())
    }

    fn poll(&mut self, id: u64) {
        let Some(call) = self.calls.get_mut(&id) else {
            return;
        };
        self.runtime.call.set(id);
        let shared = self.runtime.shared.clone();
        let waker = Arc::new(Ready { shared, call: id }).into();
        let Poll::Ready(answer) = call.as_mut().poll(&mut Context::from_waker(&waker)) else {
            return;
        };
        self.calls.remove(&id);
        let id = Value::Number(id as f64);
        match answer {
            Ok(value) => self.runtime.work(abi::work::ANSWER, [id, value]),
            Err(Error { code, message }) => {
                let fields = [id, Value::Text(code), Value::Text(message)];
                self.runtime.work(abi::work::FAIL, fields);
            }
        }
    }

    fn out(&mut self) -> abi::Batch {
        let mut records = Vec::new();
        Value::List(self.runtime.records.take()).encode(&mut records);
        let bytes = |bytes: &Vec<u8>| abi::Bytes {
            data: bytes.as_ptr(),
            length: bytes.len(),
        };
        let bodies = self.runtime.bodies.take();
        let view = |body| abi::View {
            handle: 0,
            bytes: bytes(body),
        };
        let views: Vec<_> = bodies.iter().map(view).collect();
        let out = self.out.insert(Out {
            records,
            _bodies: bodies,
            views,
        });
        abi::Batch {
            records: bytes(&out.records),
            views: out.views.as_ptr(),
            view_count: out.views.len(),
        }
    }
}
