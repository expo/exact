use crate::{
    __private::{Answer, Answering, App},
    abi, files,
    http::Reply,
    life,
    random::ChaChaRng,
    table::{bytes, drop_view, AnswerTable, ExactHold, RawTable, SlabBuf},
    timeout::Timeout,
    value::Value,
    Error,
};
#[cfg(not(target_arch = "wasm32"))]
use std::{any::Any, sync::Condvar, thread::JoinHandle};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, VecDeque},
    ffi::c_void,
    future::{poll_fn, Future},
    panic::{catch_unwind, AssertUnwindSafe},
    path::PathBuf,
    pin::Pin,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard},
    task::{Context, Poll, Wake, Waker},
    time::Duration,
};

/// Maximum poll waves per turn so a task that yields forever cannot prevent the turn ending.
const MAX_WAVES_PER_TURN: usize = 16;

type SpawnedFuture = Pin<Box<dyn Future<Output = ()>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TaskId {
    Call(u64),
    Spawned(u64),
}

thread_local! {
    /// The runtime whose turn this thread runs. Exact keeps one thread for each library in a session.
    static CURRENT: RefCell<Option<Rc<Runtime>>> = const { RefCell::new(None) };
}

pub(crate) fn current<T>(with: impl FnOnce(&Runtime) -> T) -> T {
    let runtime = CURRENT.with_borrow(Clone::clone);
    with(&runtime.expect("only the code of a source can do this, on the library's thread"))
}

pub(crate) fn try_current<T>(with: impl FnOnce(&Runtime) -> T) -> Option<T> {
    let runtime = CURRENT.with_borrow(Clone::clone)?;
    Some(with(&runtime))
}

/// What other threads can reach.
struct Shared {
    #[cfg(not(target_arch = "wasm32"))]
    host: abi::Host,
    #[cfg(target_arch = "wasm32")]
    opening: u64,
    state: Mutex<State>,
    #[cfg(not(target_arch = "wasm32"))]
    released: Condvar,
}

struct HeldEntry {
    /// Number of live `Hold` references in the library.
    count: usize,
    /// True once `EXACT_KEEP(handle)` has been emitted (or confirmed by `EXACT_KEPT`).
    kept_sent: bool,
    /// True when the handle arrived in this turn and needs `EXACT_KEEP` if still held in `out()`.
    pending_keep: bool,
}

#[derive(Default)]
struct State {
    ready: BTreeSet<TaskId>,
    /// Whether the library's thread runs a turn, which looks at this state again before it ends.
    turning: bool,
    /// Exact-owned table handles currently held by the library.
    held: BTreeMap<u64, HeldEntry>,
    /// Handles whose last `Hold` dropped after `EXACT_KEEP` was sent and need `EXACT_RELEASE`.
    free: Vec<u64>,
}

// SAFETY: Exact lets any thread call `wake` with this context at any time.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|held| held.into_inner())
    }

    /// Asks for another turn after a change to `state`.
    fn ask(&self, state: MutexGuard<'_, State>) {
        let turning = state.turning;
        drop(state);
        if !turning {
            #[cfg(not(target_arch = "wasm32"))]
            // SAFETY: Exact's own function, with its own context.
            unsafe {
                (self.host.wake)(self.host.context, self.host.opening)
            }
            #[cfg(target_arch = "wasm32")]
            // SAFETY: Exact's own wasm import.
            unsafe {
                abi::wasm::wake(self.opening)
            }
        }
    }
}

/// Holds an Exact-owned table handle until dropped.
pub(crate) struct Hold {
    shared: Arc<Shared>,
    handle: u64,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        let entry = state.held.get_mut(&self.handle).expect("a held table");
        entry.count -= 1;
        if entry.count == 0 {
            let entry = state.held.remove(&self.handle).expect("a held table");
            #[cfg(not(target_arch = "wasm32"))]
            self.shared.released.notify_all();
            if entry.kept_sent {
                state.free.push(self.handle);
                self.shared.ask(state);
            }
        }
    }
}

struct Ready {
    shared: Arc<Shared>,
    task: TaskId,
}

impl Wake for Ready {
    fn wake(self: Arc<Self>) {
        let mut state = self.shared.state();
        state.ready.insert(self.task);
        self.shared.ask(state);
    }
}

/// A result that a later turn brings.
pub(crate) struct Slot<T>(Rc<RefCell<(Option<T>, Option<Waker>)>>);

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Slot<T> {
    pub(crate) fn new() -> Self {
        Self(Rc::new(RefCell::new((None, None))))
    }

    pub(crate) fn is_waiting(&self) -> bool {
        Rc::strong_count(&self.0) > 1
    }

    pub(crate) fn give(self, value: T) {
        let mut slot = self.0.borrow_mut();
        slot.0 = Some(value);
        let waker = slot.1.take();
        drop(slot);
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    pub(crate) fn poll_ready(&self, cx: &mut Context<'_>) -> Poll<T> {
        let mut slot = self.0.borrow_mut();
        match slot.0.take() {
            Some(value) => Poll::Ready(value),
            None => {
                slot.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    async fn wait(self) -> T {
        poll_fn(|context| self.poll_ready(context)).await
    }
}

type ReplySlot = Slot<Result<Reply, String>>;
type LifeTaskSlot = Slot<Result<(u64, Option<u64>), Error>>;
type DataMetaSlot = Slot<Result<(Option<Vec<u8>>, Value), Error>>;
type ValueSlot = Slot<Result<Value, Error>>;

enum ServiceSlot {
    LifeTask(LifeTaskSlot),
    Secret(DataMetaSlot),
    File(DataMetaSlot),
    FileOpenPicked(DataMetaSlot),
    FileWatchStart(DataMetaSlot),
    Bg(ValueSlot),
}

impl ServiceSlot {
    fn fail(self, err: Error) {
        match self {
            Self::LifeTask(s) => s.give(Err(err)),
            Self::Secret(s) | Self::File(s) | Self::FileOpenPicked(s) | Self::FileWatchStart(s) => {
                s.give(Err(err))
            }
            Self::Bg(s) => s.give(Err(err)),
        }
    }
}

enum WorkPayload {
    /// Plan-encoded answer, failure, or control work without a view.
    Record,
    /// HTTP `EXACT_SEND` request with optional body view and timeout.
    Send {
        body: Option<Vec<u8>>,
        timeout: Timeout,
    },
    /// Service work whose optional view place is written at `fields[index]`.
    ViewAt { index: usize, bytes: Vec<u8> },
    /// Zero-copy owned table answer (`EXACT_ANSWER_VIEW`).
    AnswerOwned(Arc<SlabBuf>),
    /// Zero-copy Exact-owned table answer (`EXACT_ANSWER_HANDLE`).
    AnswerHandle(Arc<ExactHold>),
}

/// An answer, a failure, or a request waiting to leave on a turn batch.
struct Work {
    call: u64,
    /// The number of a request (`SEND`, `LIFE_BEGIN_TASK`, `SECRET`, `FILE`, `BG`; used on wasm32
    /// when refusing oversized work).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    request: Option<u64>,
    fields: Vec<Value>,
    payload: WorkPayload,
}

#[path = "runtime_services.rs"]
mod services;
use services::ClockState;

pub(crate) struct Runtime {
    shared: Arc<Shared>,
    work: RefCell<VecDeque<Work>>,
    /// Explicit `RawTable::keep()` handles requested during this turn.
    keeps: RefCell<Vec<u64>>,
    after_failure: Cell<bool>,
    reopen: Cell<bool>,
    turn: Cell<u64>,
    call: Cell<u64>,
    requests: Cell<u64>,
    next_timer: Cell<u64>,
    next_spawned: Cell<u64>,
    new_spawned: RefCell<Vec<(u64, SpawnedFuture)>>,
    /// The call of each HTTP request (or `abi::SESSION`), and where its reply goes.
    replies: RefCell<BTreeMap<u64, (u64, ReplySlot)>>,
    /// Pending Step 5a service replies keyed by request id.
    service_replies: RefCell<BTreeMap<u64, (u64, ServiceSlot)>>,
    /// Active timers keyed by timer id.
    timers: RefCell<BTreeMap<u64, (u64, Slot<()>)>>,
    /// Turn clock + CSPRNG state updated by `EXACT_CLOCK`.
    clock: RefCell<ClockState>,
    /// Lifecycle state and broadcast subscribers.
    life_state: Cell<u8>,
    next_life_sub: Cell<u64>,
    life_subs: RefCell<BTreeMap<u64, (VecDeque<life::Event>, Option<Waker>)>>,
    /// Active file watchers keyed by host watch id.
    watchers: RefCell<BTreeMap<u64, (VecDeque<files::Change>, Option<Waker>)>>,
    keeping: RefCell<BTreeMap<u64, Vec<Slot<Option<Hold>>>>>,
    #[cfg(not(target_arch = "wasm32"))]
    threads: RefCell<Vec<JoinHandle<()>>>,
    #[cfg(not(target_arch = "wasm32"))]
    blocking_pool: RefCell<Option<crate::blocking::Pool>>,
}

impl Runtime {
    pub fn after_failure(&self) -> bool {
        self.after_failure.get()
    }

    /// Names this turn. A thread can outlive one opening of the library, and so can what it stored.
    pub fn turn(&self) -> (u64, u64) {
        #[cfg(not(target_arch = "wasm32"))]
        let opening = self.shared.host.opening;
        #[cfg(target_arch = "wasm32")]
        let opening = self.shared.opening;
        (opening, self.turn.get())
    }

    pub fn reopen(&self) {
        self.reopen.set(true);
    }

    pub fn spawn(&self, future: SpawnedFuture) {
        let id = self.next_spawned.get() + 1;
        self.next_spawned.set(id);
        self.new_spawned.borrow_mut().push((id, future));
        self.shared.state().ready.insert(TaskId::Spawned(id));
    }

    /// Registers an Exact-owned table arriving in this turn so it is automatically kept if still
    /// live when the turn ends, and costs no `EXACT_KEEP`/`EXACT_RELEASE` if dropped sooner.
    pub fn acquire_table(&self, handle: u64) -> Hold {
        let mut state = self.shared.state();
        let entry = state.held.entry(handle).or_insert(HeldEntry {
            count: 0,
            kept_sent: false,
            pending_keep: true,
        });
        entry.count += 1;
        Hold {
            shared: self.shared.clone(),
            handle,
        }
    }

    fn work(
        &self,
        call: u64,
        kind: u8,
        fields: impl IntoIterator<Item = Value>,
        payload: WorkPayload,
    ) -> Work {
        let start = [Value::Number(f64::from(kind)), Value::Number(call as f64)];
        Work {
            call,
            request: None,
            fields: start.into_iter().chain(fields).collect(),
            payload,
        }
    }

    fn next_request(&self) -> (u64, u64) {
        let call = self.call.get();
        let number = self.requests.get() + 1;
        self.requests.set(number);
        (call, number)
    }

    /// Sends a request for the call whose code runs now (or the session for spawned work).
    pub fn send(
        &self,
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: Option<Vec<u8>>,
        timeout: Timeout,
    ) -> impl Future<Output = Result<Reply, String>> {
        let (call, number) = self.next_request();
        let slot = Slot::new();
        let mut replies = self.replies.borrow_mut();
        replies.insert(number, (call, slot.clone()));
        let headers = headers
            .into_iter()
            .map(|(name, value)| Value::List(vec![Value::Text(name), Value::Text(value)]))
            .collect();
        let fields = [
            Value::Number(number as f64),
            Value::Text(method),
            Value::Text(url),
            Value::List(headers),
        ];
        self.work.borrow_mut().push_back(Work {
            request: Some(number),
            ..self.work(
                call,
                abi::work::SEND,
                fields,
                WorkPayload::Send { body, timeout },
            )
        });
        slot.wait()
    }

    /// Refuses work that no WebAssembly batch can hold.
    #[cfg(target_arch = "wasm32")]
    fn refuse_wasm(&self, call: u64, request: Option<u64>) {
        let why = "WebAssembly memory limit: payload exceeds 16 MiB batch limit";
        match request {
            Some(request) => {
                if self.replies.borrow().contains_key(&request) {
                    self.reply(request, Err(why.into()));
                } else if let Some((_, slot)) = self.service_replies.borrow_mut().remove(&request) {
                    slot.fail(Error::code("E_TOO_LARGE", why));
                }
            }
            None => {
                let fields = ["E_TOO_LARGE".into(), why.into()];
                let failure = self.work(call, abi::work::FAIL, fields, WorkPayload::Record);
                self.work.borrow_mut().push_front(failure);
            }
        }
    }

    fn reply(&self, request: u64, reply: Result<Reply, String>) {
        let waits = self.replies.borrow_mut().remove(&request);
        if let Some((_, slot)) = waits {
            slot.give(reply);
        }
    }

    pub fn keep(&self, handle: u64) -> impl Future<Output = Option<Hold>> {
        let slot = Slot::new();
        let mut keeping = self.keeping.borrow_mut();
        let mut keeps = self.keeps.borrow_mut();
        #[cfg(target_arch = "wasm32")]
        let allowed = keeping.contains_key(&handle) || keeps.len() < abi::wasm_limit::RECORDS / 2;
        #[cfg(not(target_arch = "wasm32"))]
        let allowed = true;
        if allowed {
            let slots = keeping.entry(handle).or_default();
            if slots.is_empty() {
                keeps.push(handle);
            }
            slots.push(slot.clone());
        } else {
            slot.clone().give(None);
        }
        slot.wait()
    }
}

/// Runs `work` on another thread, and gives its result. The library waits for the thread before it
/// closes.
#[cfg(not(target_arch = "wasm32"))]
pub fn thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, Error>> {
    let result = Arc::new(Mutex::new(None));
    let waker = Arc::new(Mutex::new(None::<Waker>));
    let (given, woken) = (result.clone(), waker.clone());
    let run = move || {
        let done = catch_unwind(AssertUnwindSafe(work));
        *given.lock().expect("no code of the app holds it") = Some(done);
        let waker = woken.lock().expect("no code of the app holds it").take();
        if let Some(waker) = waker {
            waker.wake();
        }
    };
    let started = current(|runtime| {
        let started = std::thread::Builder::new().spawn(run);
        started.map(|thread| runtime.threads.borrow_mut().push(thread))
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

#[cfg(not(target_arch = "wasm32"))]
fn said(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
    text.or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "it panicked".into())
}

/// Keeps handle-0 buffers valid until Exact calls `release`.
#[allow(dead_code)]
enum OutBacking {
    Body(Vec<u8>),
    #[cfg(target_arch = "wasm32")]
    Slab(Arc<SlabBuf>),
}

/// The work of a turn, whose handle-0 addresses are good until Exact calls `release`.
struct Out {
    records: Vec<u8>,
    _backings: Vec<OutBacking>,
    views: Vec<abi::View>,
}

/// One open library.
struct Open<A> {
    app: Option<Rc<A>>,
    calls: BTreeMap<u64, Answering>,
    spawned: BTreeMap<u64, SpawnedFuture>,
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
        function_count: functions.len(),
        open: open::<A>,
        turn: turn::<A>,
        release: release::<A>,
        close: close::<A>,
        drop_view: Some(drop_view),
    }
}

/// The address of a direct function.
#[repr(transparent)]
pub struct Function(pub *const c_void);

// SAFETY: it is the address of code.
unsafe impl Sync for Function {}

unsafe extern "C" fn open<A: App>(host: *const abi::Host) -> *mut c_void {
    #[cfg(not(target_arch = "wasm32"))]
    let shared = {
        // SAFETY: `host` is valid during this call.
        let host = unsafe { *host };
        Shared {
            host,
            state: Mutex::default(),
            released: Condvar::new(),
        }
    };
    #[cfg(target_arch = "wasm32")]
    let shared = {
        if host.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: `host` is valid during this call; read only `opening` because `wake` is 0.
        let opening = unsafe { std::ptr::addr_of!((*host).opening).read() };
        Shared {
            opening,
            state: Mutex::default(),
        }
    };
    let runtime = Runtime {
        shared: Arc::new(shared),
        work: RefCell::default(),
        keeps: RefCell::default(),
        after_failure: Cell::default(),
        reopen: Cell::default(),
        turn: Cell::default(),
        call: Cell::default(),
        requests: Cell::default(),
        next_timer: Cell::default(),
        next_spawned: Cell::default(),
        new_spawned: RefCell::default(),
        replies: RefCell::default(),
        service_replies: RefCell::default(),
        timers: RefCell::default(),
        clock: RefCell::default(),
        life_state: Cell::new(abi::life_kind::FOREGROUND),
        next_life_sub: Cell::default(),
        life_subs: RefCell::default(),
        watchers: RefCell::default(),
        keeping: RefCell::default(),
        #[cfg(not(target_arch = "wasm32"))]
        threads: RefCell::default(),
        #[cfg(not(target_arch = "wasm32"))]
        blocking_pool: RefCell::default(),
    };
    let open: Open<A> = Open {
        app: None,
        calls: BTreeMap::new(),
        spawned: BTreeMap::new(),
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
    // The addresses of this turn are no longer good, also for what runs in `close`.
    open.runtime.turn.set(open.runtime.turn.get() + 1);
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
    // A panic in the app's own `drop` leaves nothing behind, and never reaches Exact.
    let quietly = |work: &mut dyn FnMut()| {
        let _ = catch_unwind(AssertUnwindSafe(work));
    };
    while let Some((_, call)) = open.calls.pop_first() {
        let mut call = Some(call);
        quietly(&mut || drop(call.take()));
    }
    while let Some((_, task)) = open.spawned.pop_first() {
        let mut task = Some(task);
        quietly(&mut || drop(task.take()));
    }
    for (_, task) in runtime.new_spawned.take() {
        let mut task = Some(task);
        quietly(&mut || drop(task.take()));
    }
    quietly(&mut || drop(open.app.take()));
    drop(open);
    CURRENT.set(None);
    // Drop any queued work holding `ExactHold`s before waiting for external threads to finish.
    runtime.work.take();
    runtime.replies.take();
    runtime.keeping.take();
    runtime.service_replies.take();
    runtime.timers.take();
    runtime.life_subs.take();
    runtime.watchers.take();
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(pool) = runtime.blocking_pool.take() {
            pool.shutdown();
        }
        for thread in runtime.threads.take() {
            let _ = thread.join();
        }
        // A thread that the app started by itself can still read a kept table.
        let mut state = runtime.shared.state();
        while !state.held.is_empty() {
            let waited = runtime.shared.released.wait(state);
            state = waited.unwrap_or_else(|held| held.into_inner());
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub mod wasm {
    use super::*;

    thread_local! {
        static RESERVE: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    }

    /// Reserves `length` bytes aligned to 8 in linear memory, or null if memory is exhausted.
    pub fn reserve(length: usize) -> *mut u8 {
        let Some(words) = length.checked_add(7).map(|n| (n / 8).max(1)) else {
            return std::ptr::null_mut();
        };
        RESERVE.with_borrow_mut(|buf| {
            if buf.capacity() < words {
                let extra = words - buf.len();
                if buf.try_reserve_exact(extra).is_err() {
                    return std::ptr::null_mut();
                }
            }
            if buf.len() < words {
                buf.resize(words, 0);
            }
            buf.as_mut_ptr().cast()
        })
    }

    /// Allocates `length` 8-byte-aligned bytes in linear memory for a host-owned table.
    pub fn alloc(length: usize) -> *mut u8 {
        let size = length.max(8);
        let Ok(layout) = std::alloc::Layout::from_size_align(size, 8) else {
            return std::ptr::null_mut();
        };
        // SAFETY: `size >= 8` and alignment 8 is a valid non-zero power of two.
        unsafe { std::alloc::alloc(layout) }
    }

    /// Frees a buffer previously returned by `alloc` with the same `length`.
    ///
    /// # Safety
    /// `ptr` must have been returned by `alloc(length)` and not yet freed.
    pub unsafe fn free(ptr: *mut u8, length: usize) {
        if ptr.is_null() {
            return;
        }
        let size = length.max(8);
        if let Ok(layout) = std::alloc::Layout::from_size_align(size, 8) {
            // SAFETY: caller guarantees `ptr` came from `alloc(length)`.
            unsafe { std::alloc::dealloc(ptr, layout) };
        }
    }

    /// Releases a `Table<T>` handle returned from a direct function on WebAssembly.
    ///
    /// # Safety
    /// `handle` must come from a direct function returning `Table<T>` and be called once.
    pub unsafe fn drop_view(handle: u64) {
        unsafe { crate::table::drop_view(handle) };
    }

    /// # Safety
    /// `host` must point to a valid `abi::Host` in linear memory for the duration of this call.
    pub unsafe fn open<A: App>(host: *const abi::Host) -> *mut c_void {
        unsafe { super::open::<A>(host) }
    }

    /// # Safety
    /// `app` must come from `open::<A>`; `events` and `work` must point to valid `abi::Batch`es.
    pub unsafe fn turn<A: App>(
        app: *mut c_void,
        events: *const abi::Batch,
        work: *mut abi::Batch,
    ) -> i32 {
        unsafe { super::turn::<A>(app, events, work) }
    }

    /// # Safety
    /// `app` must come from `open::<A>` and match a prior `turn` that returned 0.
    pub unsafe fn release<A: App>(app: *mut c_void) {
        unsafe { super::release::<A>(app) }
    }

    /// # Safety
    /// `app` must come from `open::<A>` and must not be used after this call returns.
    pub unsafe fn close<A: App>(app: *mut c_void) {
        unsafe { super::close::<A>(app) }
    }
}

impl<A: App> Open<A> {
    fn run(&mut self, events: &abi::Batch) -> Option<abi::Batch> {
        let runtime = self.runtime.clone();
        runtime.shared.state().turning = true;
        // SAFETY: Exact's batch, which is valid during the turn.
        let (records, views) = unsafe {
            (
                bytes(&events.records),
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
        for _ in 0..MAX_WAVES_PER_TURN {
            for (id, task) in runtime.new_spawned.take() {
                self.spawned.insert(id, task);
            }
            let ready = std::mem::take(&mut runtime.shared.state().ready);
            if ready.is_empty() {
                break;
            }
            for task in ready {
                self.poll(task);
            }
        }
        for (id, task) in runtime.new_spawned.take() {
            self.spawned.insert(id, task);
        }
        #[cfg(not(target_arch = "wasm32"))]
        for thread in runtime
            .threads
            .borrow_mut()
            .extract_if(.., |t| t.is_finished())
        {
            let _ = thread.join();
        }
        Some(self.out())
    }

    fn hear(&mut self, fields: Vec<Value>, views: &[abi::View]) -> Option<()> {
        let runtime = &self.runtime;
        let mut fields = fields.into_iter();
        let mut next = || fields.next();
        let kind = u8::try_from(next()?.whole()?).ok()?;
        match kind {
            abi::event::OPENED => {
                runtime.call.set(abi::SESSION);
                runtime.after_failure.set(next()? == Value::Bool(true));
                self.app = Some(Rc::new(A::default()));
            }
            abi::event::CALL => {
                let (id, source) = (next()?.whole()?, next()?);
                let (Value::List(args), Value::List(places)) = (next()?, next()?) else {
                    return None;
                };
                let table = |place: &Value| {
                    let view = views.get(place.whole()? as usize)?;
                    Some(RawTable {
                        turn: runtime.turn(),
                        handle: view.handle,
                        bytes: view.bytes,
                    })
                };
                let tables = places.iter().map(table).collect::<Option<_>>()?;
                runtime.call.set(id);
                let call = self.app.clone()?.call(source.text()?, args, tables);
                self.calls.insert(id, call);
                runtime.shared.state().ready.insert(TaskId::Call(id));
            }
            abi::event::DROPPED => {
                let id = next()?.whole()?;
                self.calls.remove(&id);
                runtime.work.borrow_mut().retain(|work| work.call != id);
                // Another call can wait for a request of this one.
                let mut replies = runtime.replies.borrow_mut();
                let stopped = replies.extract_if(.., |_, (call, _)| *call == id);
                let stopped: Vec<_> = stopped.collect();
                drop(replies);
                for (_, (_, slot)) in stopped {
                    slot.give(Err("the call that sent it was dropped".into()));
                }
                let mut svc = runtime.service_replies.borrow_mut();
                let stopped_svc: Vec<_> = svc.extract_if(.., |_, (call, _)| *call == id).collect();
                drop(svc);
                for (_, (_, slot)) in stopped_svc {
                    slot.fail(Error::code("E_CANCELLED", "the call was dropped"));
                }
                runtime
                    .timers
                    .borrow_mut()
                    .retain(|_, (call, _)| *call != id);
            }
            abi::event::REPLY => {
                let (request, status) = (next()?.whole()?, next()?.whole()?);
                let Value::List(raw_headers) = next()? else {
                    return None;
                };
                let mut headers = Vec::with_capacity(raw_headers.len());
                for pair in raw_headers {
                    let Value::List(mut pair) = pair else {
                        return None;
                    };
                    if pair.len() != 2 {
                        return None;
                    }
                    let Value::Text(value) = pair.pop()? else {
                        return None;
                    };
                    let Value::Text(name) = pair.pop()? else {
                        return None;
                    };
                    headers.push((name, value));
                }
                let view = views.get(next()?.whole()? as usize)?;
                let body = read_view(view)?;
                let status = u16::try_from(status).ok()?;
                runtime.reply(
                    request,
                    Ok(Reply {
                        status,
                        headers,
                        body,
                    }),
                );
            }
            abi::event::REPLY_FAILED => {
                let request = next()?.whole()?;
                let reason = next()?.text()?.to_owned();
                runtime.reply(request, Err(reason));
            }
            abi::event::KEPT => {
                let handle = next()?.whole()?;
                let kept = next()? == Value::Bool(true);
                if let Some(slots) = runtime.keeping.borrow_mut().remove(&handle) {
                    if kept {
                        let mut state = runtime.shared.state();
                        let entry = state.held.entry(handle).or_insert(HeldEntry {
                            count: 0,
                            kept_sent: true,
                            pending_keep: false,
                        });
                        entry.count += slots.len();
                        entry.kept_sent = true;
                        entry.pending_keep = false;
                    }
                    for slot in slots {
                        slot.give(kept.then(|| Hold {
                            shared: runtime.shared.clone(),
                            handle,
                        }));
                    }
                } else if !kept {
                    // WebAssembly rejected an auto-keep (256 MiB cap): stop expecting release.
                    let mut state = runtime.shared.state();
                    if let Some(entry) = state.held.get_mut(&handle) {
                        entry.kept_sent = false;
                    }
                }
            }
            abi::event::CLOCK => {
                let wall_secs = next()?.whole()?;
                let wall_nanos = u32::try_from(next()?.whole()?).ok()?;
                let mono_secs = next()?.whole()?;
                let mono_nanos = u32::try_from(next()?.whole()?).ok()?;
                let Value::List(words) = next()? else {
                    return None;
                };
                if words.len() != 8 {
                    return None;
                }
                let mut entropy = [0u32; 8];
                for (i, w) in words.iter().enumerate() {
                    entropy[i] = u32::try_from(w.whole()?).ok()?;
                }
                let mut clock = runtime.clock.borrow_mut();
                clock.has_clock = true;
                clock.wall_secs = wall_secs;
                clock.wall_nanos = wall_nanos;
                clock.mono_secs = mono_secs;
                clock.mono_nanos = mono_nanos;
                clock.rng.reseed(entropy);
            }
            abi::event::TIMER_FIRED => {
                let timer_id = next()?.whole()?;
                if let Some((_, slot)) = runtime.timers.borrow_mut().remove(&timer_id) {
                    slot.give(());
                }
            }
            abi::event::LIFE => {
                let kind_code = u8::try_from(next()?.whole()?).ok()?;
                let task_id = next()?.whole()?;
                if matches!(
                    kind_code,
                    abi::life_kind::FOREGROUND | abi::life_kind::BACKGROUND
                ) {
                    runtime.life_state.set(kind_code);
                }
                if let Some(ev) = life::Event::from_wire(kind_code, task_id) {
                    let mut wakers = Vec::new();
                    for (queue, waker) in runtime.life_subs.borrow_mut().values_mut() {
                        queue.push_back(ev);
                        if let Some(w) = waker.take() {
                            wakers.push(w);
                        }
                    }
                    for w in wakers {
                        w.wake();
                    }
                }
            }
            abi::event::LIFE_TASK_RESULT => {
                let request = next()?.whole()?;
                let ok = next()? == Value::Bool(true);
                let task_id = next()?.whole()?;
                let remaining_ms = match next()? {
                    Value::Option(Some(inner)) => Some(inner.whole()?),
                    Value::Option(None) => None,
                    _ => return None,
                };
                let code = next()?.text()?.to_owned();
                let message = next()?.text()?.to_owned();
                if let Some((_, slot)) = runtime.service_replies.borrow_mut().remove(&request) {
                    match slot {
                        ServiceSlot::LifeTask(slot) => {
                            if ok {
                                if slot.is_waiting() {
                                    slot.give(Ok((task_id, remaining_ms)));
                                } else if task_id != 0 {
                                    // The caller dropped `begin_background_task` before the host
                                    // reply arrived; release the OS task immediately.
                                    runtime.end_life_task(task_id);
                                }
                            } else {
                                slot.give(Err(Error::code(&code, message)));
                            }
                        }
                        other => other.fail(Error::code("E_PROTOCOL", "mismatched service reply")),
                    }
                }
            }
            abi::event::SECRET_RESULT => {
                let request = next()?.whole()?;
                let ok = next()? == Value::Bool(true);
                let data = match next()? {
                    Value::Option(Some(inner)) => {
                        let view = views.get(inner.whole()? as usize)?;
                        Some(read_view(view)?)
                    }
                    Value::Option(None) => None,
                    _ => return None,
                };
                let meta = next()?;
                let code = next()?.text()?.to_owned();
                let message = next()?.text()?.to_owned();
                if let Some((_, slot)) = runtime.service_replies.borrow_mut().remove(&request) {
                    let res = if ok {
                        Ok((data, meta))
                    } else {
                        Err(Error::code(&code, message))
                    };
                    match slot {
                        ServiceSlot::Secret(s) => s.give(res),
                        other => other.fail(Error::code("E_PROTOCOL", "mismatched service reply")),
                    }
                }
            }
            abi::event::FILE_RESULT => {
                let request = next()?.whole()?;
                let ok = next()? == Value::Bool(true);
                let data = match next()? {
                    Value::Option(Some(inner)) => {
                        let view = views.get(inner.whole()? as usize)?;
                        Some(read_view(view)?)
                    }
                    Value::Option(None) => None,
                    _ => return None,
                };
                let meta = next()?;
                let code = next()?.text()?.to_owned();
                let message = next()?.text()?.to_owned();
                if let Some((_, slot)) = runtime.service_replies.borrow_mut().remove(&request) {
                    match slot {
                        ServiceSlot::File(s) => {
                            let res = if ok {
                                Ok((data, meta))
                            } else {
                                Err(Error::code(&code, message))
                            };
                            s.give(res);
                        }
                        ServiceSlot::FileOpenPicked(s) => {
                            if ok && !s.is_waiting() {
                                // Caller dropped `open_picked` before the reply arrived: release
                                // the host lease and any detached unix fd immediately.
                                if let Value::List(fields) = &meta {
                                    if let Some(Value::Number(n)) = fields.first() {
                                        if *n > 0.0 {
                                            runtime.close_picked_lease(*n as u64);
                                        }
                                    }
                                    #[cfg(all(unix, not(target_arch = "wasm32")))]
                                    if let Some(Value::Option(Some(inner))) = fields.get(2) {
                                        if let Value::Number(fd_num) = inner.as_ref() {
                                            let fd = *fd_num as i32;
                                            if fd >= 0 {
                                                use std::os::fd::{FromRawFd, OwnedFd};
                                                // SAFETY: detached fd owned exclusively by this dropped reply.
                                                unsafe { drop(OwnedFd::from_raw_fd(fd)) };
                                            }
                                        }
                                    }
                                }
                            } else {
                                let res = if ok {
                                    Ok((data, meta))
                                } else {
                                    Err(Error::code(&code, message))
                                };
                                s.give(res);
                            }
                        }
                        ServiceSlot::FileWatchStart(s) => {
                            if ok {
                                let watch_id = match &meta {
                                    Value::Number(n) if *n > 0.0 => *n as u64,
                                    _ => 0,
                                };
                                if !s.is_waiting() {
                                    if watch_id != 0 {
                                        runtime.stop_watch(watch_id);
                                    }
                                } else {
                                    // Register before any later `FILE_CHANGED` record in this batch.
                                    if watch_id != 0 {
                                        runtime.register_watch(watch_id);
                                    }
                                    s.give(Ok((data, meta)));
                                }
                            } else {
                                s.give(Err(Error::code(&code, message)));
                            }
                        }
                        other => other.fail(Error::code("E_PROTOCOL", "mismatched service reply")),
                    }
                }
            }
            abi::event::FILE_CHANGED => {
                let watch_id = next()?.whole()?;
                let change_code = u8::try_from(next()?.whole()?).ok()?;
                let path = next()?.text()?.to_owned();
                if let Some(kind) = files::ChangeKind::from_wire(change_code) {
                    let waker = {
                        let mut watchers = runtime.watchers.borrow_mut();
                        if let Some((queue, waker)) = watchers.get_mut(&watch_id) {
                            queue.push_back(files::Change {
                                kind,
                                path: PathBuf::from(path),
                            });
                            waker.take()
                        } else {
                            None
                        }
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            }
            abi::event::BG_RESULT => {
                let request = next()?.whole()?;
                let ok = next()? == Value::Bool(true);
                let val = next()?;
                let code = next()?.text()?.to_owned();
                let message = next()?.text()?.to_owned();
                if let Some((_, slot)) = runtime.service_replies.borrow_mut().remove(&request) {
                    match slot {
                        ServiceSlot::Bg(slot) => {
                            if ok {
                                slot.give(Ok(val));
                            } else {
                                slot.give(Err(Error::code(&code, message)));
                            }
                        }
                        other => other.fail(Error::code("E_PROTOCOL", "mismatched service reply")),
                    }
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn poll(&mut self, task: TaskId) {
        let shared = self.runtime.shared.clone();
        let waker = Arc::new(Ready { shared, task }).into();
        let mut cx = Context::from_waker(&waker);
        match task {
            TaskId::Call(id) => {
                let Some(call) = self.calls.get_mut(&id) else {
                    return;
                };
                self.runtime.call.set(id);
                let Poll::Ready(answer) = call.as_mut().poll(&mut cx) else {
                    return;
                };
                self.calls.remove(&id);
                let work = match answer {
                    Ok(Answer::Value(value)) => {
                        self.runtime
                            .work(id, abi::work::ANSWER, [value], WorkPayload::Record)
                    }
                    Ok(Answer::Table(AnswerTable::Owned(buf))) => self.runtime.work(
                        id,
                        abi::work::ANSWER_VIEW,
                        [],
                        WorkPayload::AnswerOwned(buf),
                    ),
                    Ok(Answer::Table(AnswerTable::Exact(hold))) => {
                        let handle = hold.handle();
                        self.runtime.work(
                            id,
                            abi::work::ANSWER_HANDLE,
                            [Value::Number(handle as f64)],
                            WorkPayload::AnswerHandle(hold),
                        )
                    }
                    Err(Error { code, message }) => {
                        let fields = [Value::Text(code), Value::Text(message)];
                        self.runtime
                            .work(id, abi::work::FAIL, fields, WorkPayload::Record)
                    }
                };
                self.runtime.work.borrow_mut().push_back(work);
            }
            TaskId::Spawned(id) => {
                let Some(future) = self.spawned.get_mut(&id) else {
                    return;
                };
                self.runtime.call.set(abi::SESSION);
                if future.as_mut().poll(&mut cx).is_ready() {
                    self.spawned.remove(&id);
                }
            }
        }
    }

    /// Packs the turn's work into a batch. Native hosts impose no record-count or byte-size limit;
    /// WebAssembly splits across turns with `EXACT_AGAIN` at the WebAssembly memory limits.
    fn out(&mut self) -> abi::Batch {
        let runtime = &self.runtime;
        let mut out = Out {
            records: Vec::new(),
            _backings: Vec::new(),
            views: Vec::new(),
        };
        Value::List(Vec::new()).encode(&mut out.records);
        #[cfg(target_arch = "wasm32")]
        let head = out.records.len();
        let mut count = 0usize;

        // Reserve room on WebAssembly for pending auto-keeps (they must leave in this turn) and
        // the trailing AGAIN/REOPEN record. Native hosts impose no byte cap or refusal, chunking
        // large bursts across turns with `EXACT_AGAIN` so dropped calls stop promptly.
        #[cfg(target_arch = "wasm32")]
        let (room, max_bytes) = (abi::wasm_limit::RECORDS - 1, abi::wasm_limit::BYTES);
        #[cfg(not(target_arch = "wasm32"))]
        let room = 4_096usize;

        for handle in runtime.keeps.take() {
            record(abi::work::KEEP, Some(handle), &mut out.records);
            count += 1;
        }

        #[cfg(target_arch = "wasm32")]
        let pending_keeps_reserve = runtime
            .shared
            .state()
            .held
            .values()
            .filter(|e| e.pending_keep)
            .count();
        #[cfg(not(target_arch = "wasm32"))]
        let pending_keeps_reserve = 0usize;

        let work_room = room.saturating_sub(pending_keeps_reserve);
        let mut more = false;
        #[cfg(target_arch = "wasm32")]
        let mut view_bytes = 0usize;

        loop {
            let next = runtime.work.borrow_mut().pop_front();
            let Some(mut work) = next else { break };
            let start = out.records.len();
            match &work.payload {
                WorkPayload::Record | WorkPayload::AnswerHandle(_) => {}
                WorkPayload::Send { body, timeout } => {
                    let place = body.as_ref().map(|_| out.views.len() as f64);
                    work.fields
                        .push(Value::Option(place.map(|p| Box::new(Value::Number(p)))));
                    work.fields.push(timeout.encode());
                }
                WorkPayload::ViewAt { index, .. } => {
                    work.fields[*index] =
                        Value::Option(Some(Box::new(Value::Number(out.views.len() as f64))));
                }
                WorkPayload::AnswerOwned(_) => {
                    work.fields.push(Value::Number(out.views.len() as f64));
                }
            }

            let fields = Value::List(work.fields);
            fields.encode(&mut out.records);

            #[cfg(target_arch = "wasm32")]
            {
                let payload_bytes = match &work.payload {
                    WorkPayload::Send { body, .. } => body.as_ref().map_or(0, Vec::len),
                    WorkPayload::ViewAt { bytes, .. } => bytes.len(),
                    WorkPayload::AnswerOwned(buf) => buf.len(),
                    WorkPayload::Record | WorkPayload::AnswerHandle(_) => 0,
                };
                // Room for pending auto-keeps + trailing AGAIN/REOPEN record.
                let spare = 64 + pending_keeps_reserve * 24;
                if head + out.records.len() - start + payload_bytes + spare > max_bytes {
                    out.records.truncate(start);
                    runtime.refuse_wasm(work.call, work.request);
                    continue;
                }
                if count >= work_room
                    || out.records.len() + view_bytes + payload_bytes + spare > max_bytes
                {
                    out.records.truncate(start);
                    let Value::List(mut fields) = fields else {
                        unreachable!("it was made a list above")
                    };
                    match &work.payload {
                        WorkPayload::Send { .. } => {
                            fields.pop();
                            fields.pop();
                        }
                        WorkPayload::ViewAt { index, .. } => {
                            fields[*index] = Value::Option(None);
                        }
                        WorkPayload::AnswerOwned(_) => {
                            fields.pop();
                        }
                        WorkPayload::Record | WorkPayload::AnswerHandle(_) => {}
                    }
                    runtime
                        .work
                        .borrow_mut()
                        .push_front(Work { fields, ..work });
                    more = true;
                    break;
                }
                view_bytes += payload_bytes;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if count >= work_room {
                out.records.truncate(start);
                let Value::List(mut fields) = fields else {
                    unreachable!("it was made a list above")
                };
                match &work.payload {
                    WorkPayload::Send { .. } => {
                        fields.pop();
                        fields.pop();
                    }
                    WorkPayload::ViewAt { index, .. } => {
                        fields[*index] = Value::Option(None);
                    }
                    WorkPayload::AnswerOwned(_) => {
                        fields.pop();
                    }
                    WorkPayload::Record | WorkPayload::AnswerHandle(_) => {}
                }
                runtime
                    .work
                    .borrow_mut()
                    .push_front(Work { fields, ..work });
                more = true;
                break;
            }

            count += 1;
            match work.payload {
                WorkPayload::Record => {}
                WorkPayload::AnswerHandle(hold) => {
                    // Dropping `hold` after writing `ANSWER_HANDLE` queues `RELEASE` below if it
                    // was kept across turns, or skips `KEEP`+`RELEASE` completely if same-turn!
                    drop(hold);
                }
                WorkPayload::Send {
                    body: Some(body), ..
                }
                | WorkPayload::ViewAt { bytes: body, .. } => {
                    let view = abi::View {
                        handle: 0,
                        bytes: abi::Bytes {
                            data: body.as_ptr(),
                            length: body.len(),
                        },
                    };
                    out._backings.push(OutBacking::Body(body));
                    out.views.push(view);
                }
                WorkPayload::Send { body: None, .. } => {}
                WorkPayload::AnswerOwned(buf) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        out.views.push(crate::table::into_raw_view(buf));
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        let view = abi::View {
                            handle: 0,
                            bytes: abi::Bytes {
                                data: buf.bytes().as_ptr(),
                                length: buf.len(),
                            },
                        };
                        out._backings.push(OutBacking::Slab(buf));
                        out.views.push(view);
                    }
                }
            }
        }

        // Emit `EXACT_KEEP` for any incoming `Table<T>` still alive after this turn's work, and
        // emit `EXACT_RELEASE` for previously kept tables whose last clone dropped.
        let mut state = runtime.shared.state();
        let mut auto_keeps = Vec::new();
        for (&handle, entry) in state.held.iter_mut() {
            if entry.pending_keep {
                entry.pending_keep = false;
                entry.kept_sent = true;
                auto_keeps.push(handle);
            }
        }
        let release_cap = room.saturating_sub(count + auto_keeps.len());
        let release_count = state.free.len().min(release_cap);
        let releases: Vec<u64> = state.free.drain(..release_count).collect();
        state.turning = false;
        let ready = !state.ready.is_empty() || !state.free.is_empty();
        drop(state);

        for handle in auto_keeps {
            record(abi::work::KEEP, Some(handle), &mut out.records);
            count += 1;
        }
        for handle in releases {
            record(abi::work::RELEASE, Some(handle), &mut out.records);
            count += 1;
        }

        // A library that closes waits for its answers, and not for calls that go on.
        let reopen = !more && runtime.reopen.get();
        if more || ready || reopen {
            let last = match reopen {
                true => abi::work::REOPEN,
                false => abi::work::AGAIN,
            };
            record(last, None, &mut out.records);
            count += 1;
        }
        out.records[1..5].copy_from_slice(&(count as u32).to_le_bytes());
        let out = self.out.insert(out);
        abi::Batch {
            records: abi::Bytes {
                data: out.records.as_ptr(),
                length: out.records.len(),
            },
            views: out.views.as_ptr(),
            view_count: out.views.len(),
        }
    }
}

fn record(kind: u8, handle: Option<u64>, out: &mut Vec<u8>) {
    let kind = Value::Number(f64::from(kind));
    let handle = handle.map(|handle| Value::Number(handle as f64));
    Value::List([kind].into_iter().chain(handle).collect()).encode(out);
}

fn read_view(view: &abi::View) -> Option<Vec<u8>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // SAFETY: Exact's view, which is valid during the turn.
        Some(unsafe { bytes(&view.bytes) }.to_vec())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let length = view.bytes.length;
        if length == 0 {
            return Some(Vec::new());
        }
        let mut buf = vec![0u8; length];
        // SAFETY: `buf` holds `length` writable bytes.
        let status = unsafe { abi::wasm::read(view.handle, 0, length, buf.as_mut_ptr()) };
        (status == 0).then_some(buf)
    }
}
