//! The same tests over the same small app in Rust and in C (LLP 1279, step 1).
use exact_app::__private::{
    self as app_priv, Answer as AppAnswer, Answering, App, RawTable, Value as AppValue,
};
use exact_app::http;
use exact_js_value::slab::{encode_rows, ColumnKind, SlabLayout, StringOffsetUnit};
use exact_library_abi as abi;
use exact_library_carrier::{
    Answer, Carrier, Export, Failure, Library, Replies, Reply, Request, Services, Table, Token,
};
use exact_library_fixtures::{
    exact_library_notes_c, exact_library_notes_rust, notes_layout, Best, BestFunction, SOURCES,
    TYPES,
};
use exact_plan::Value;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    future::{poll_fn, Future},
    mem::offset_of,
    panic::{catch_unwind, AssertUnwindSafe},
    rc::Rc,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{channel, Receiver, Sender},
        Mutex, OnceLock,
    },
    task::Poll,
    time::Duration,
};

fn libraries() -> Vec<(&'static str, Library)> {
    let rust = unsafe { Library::new(exact_library_notes_rust(&abi::Platform::NONE)) };
    let c = unsafe { Library::new(exact_library_notes_c(&abi::Platform::NONE)) };
    vec![("Rust", rust.unwrap()), ("C", c.unwrap())]
}

include!("shared/suite.rs");

#[test]
fn the_header_and_the_rust_types_agree() {
    let mut header = [0; 32];
    let length = unsafe { notes_layout(header.as_mut_ptr()) };
    let rust = [
        size_of::<abi::Bytes>(),
        offset_of!(abi::Bytes, length),
        size_of::<abi::View>(),
        offset_of!(abi::View, bytes),
        size_of::<abi::Batch>(),
        offset_of!(abi::Batch, views),
        offset_of!(abi::Batch, view_count),
        size_of::<abi::Host>(),
        offset_of!(abi::Host, context),
        offset_of!(abi::Host, wake),
        size_of::<abi::Library>(),
        offset_of!(abi::Library, exports),
        offset_of!(abi::Library, functions),
        offset_of!(abi::Library, function_count),
        offset_of!(abi::Library, open),
        offset_of!(abi::Library, turn),
        offset_of!(abi::Library, release),
        offset_of!(abi::Library, close),
        offset_of!(abi::Library, drop_view),
        size_of::<abi::Platform>(),
        offset_of!(abi::Platform, class_loader),
    ];
    assert_eq!(header[..length], rust);
}

#[test]
fn a_reply_runs_one_of_the_calls_that_wait() {
    static POLLS: AtomicU32 = AtomicU32::new(0);
    #[derive(Default)]
    struct Waiting;
    impl App for Waiting {
        fn call(self: Rc<Self>, _: &str, _: Vec<AppValue>, _: Vec<RawTable>) -> Answering {
            let mut reply = Box::pin(http::get("https://notes.test/").send());
            Box::pin(poll_fn(move |context| {
                POLLS.fetch_add(1, Ordering::Relaxed);
                let reply = reply.as_mut().poll(context);
                reply.map(|reply| {
                    reply
                        .map(|_| AppAnswer::Value(AppValue::Unit))
                        .map_err(Into::into)
                })
            }))
        }
    }
    let exports = Value::list(vec![]).to_bytes().leak();
    let library = Box::leak(Box::new(app_priv::library::<Waiting>(exports, &[])));
    let library = unsafe { Library::new(library) }.unwrap();
    for waiting in [10, 100, 1_000] {
        let session = Session::new(library.clone());
        let calls: Vec<_> = (0..waiting).map(|_| session.ask("any", vec![])).collect();
        let requests: Vec<_> = calls.iter().map(|_| session.sent().0).collect();
        POLLS.store(0, Ordering::Relaxed);
        session.replies.give(requests[waiting / 2], ok(200, ""));
        assert_eq!(value(&calls[waiting / 2]), Ok(Value::Unit));
        assert_eq!(POLLS.load(Ordering::Relaxed), 1, "with {waiting} calls");
        session.carrier.close();
    }
}

/// What `Careless` found out while its library closed.
static READ_AT_CLOSE: Mutex<Option<bool>> = Mutex::new(None);

/// An app that uses the SDK in unusual ways that Rust allows.
#[derive(Default)]
struct Careless {
    table: Cell<Option<RawTable>>,
    lent: RefCell<Option<Answering>>,
}

struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("the test asked for it");
    }
}

impl App for Careless {
    fn call(
        self: Rc<Self>,
        source: &str,
        _args: Vec<AppValue>,
        tables: Vec<RawTable>,
    ) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            let number = |n: usize| Ok(AppAnswer::Value(AppValue::Number(n as f64)));
            match source.as_str() {
                "keep twice" => {
                    let (one, two) = (tables[0].keep(), tables[0].keep());
                    let (one, two) = (one.await?, two.await?);
                    drop(one);
                    // The release goes out with this turn, and the reply comes in a later one.
                    let _ = http::get("https://notes.test/").send().await;
                    let read = two.iter().map(|byte| usize::from(*byte)).sum();
                    drop(two);
                    number(read)
                }
                "send" => {
                    for _ in 0..3 {
                        drop(http::get("https://notes.test/").send().await);
                    }
                    number(3)
                }
                "keep and drop" => {
                    let (one, two) = (tables[0].keep(), tables[0].keep());
                    drop(one);
                    let two = two.await?;
                    drop(http::get("https://notes.test/").send().await);
                    number(two.iter().map(|byte| usize::from(*byte)).sum())
                }
                "sign out" => {
                    exact_app::reopen();
                    number(0)
                }
                "bomb" => {
                    let _bomb = Bomb;
                    std::future::pending().await
                }
                "spin" => {
                    poll_fn(|context| {
                        context.waker().wake_by_ref();
                        Poll::<()>::Pending
                    })
                    .await;
                    number(0)
                }
                "large" => {
                    let bytes = 18usize << 20;
                    Ok(AppAnswer::Value(AppValue::Text("x".repeat(bytes))))
                }
                "large post" => {
                    let body = vec![42u8; 18usize << 20];
                    let reply = http::post("https://notes.test/").body(body).send().await?;
                    number(reply.status as usize)
                }
                "keep large" => {
                    let kept = tables[0].keep().await?;
                    let _ = http::get("https://notes.test/").send().await;
                    let len = kept.len();
                    drop(kept);
                    number(len)
                }
                "lend" => {
                    let mut reply: Answering = Box::pin(async {
                        let reply = http::get("https://notes.test/").send().await;
                        reply
                            .map(|_| AppAnswer::Value(AppValue::Unit))
                            .map_err(Into::into)
                    });
                    poll_fn(|context| Poll::Ready(reply.as_mut().poll(context).is_ready())).await;
                    *self.lent.borrow_mut() = Some(reply);
                    std::future::pending().await
                }
                "borrow" => {
                    let lent = self.lent.take().expect("a call lent its request");
                    lent.await
                }
                "flood" => {
                    let send = |_| Box::pin(http::get("https://notes.test/").send());
                    let mut sent: Vec<_> = (0..40_000).map(send).collect();
                    poll_fn(|context| {
                        for sent in &mut sent {
                            let _ = sent.as_mut().poll(context);
                        }
                        Poll::<()>::Pending
                    })
                    .await;
                    number(0)
                }
                "burst" => {
                    let mut sent: Vec<_> = (0..5)
                        .map(|_| Box::pin(http::get("https://notes.test/").send()))
                        .collect();
                    poll_fn(|context| {
                        sent.retain_mut(|sent| sent.as_mut().poll(context).is_pending());
                        if sent.is_empty() {
                            Poll::Ready(())
                        } else {
                            Poll::Pending
                        }
                    })
                    .await;
                    number(5)
                }
                "read range" => {
                    let (base, sub, sub_bytes) = tables[0].read(|whole| {
                        let base = whole.as_ptr() as usize;
                        tables[0].read_range(10..26, |slice| {
                            (base, slice.as_ptr() as usize, slice.to_vec())
                        })
                    });
                    assert_eq!(sub, base + 10, "Table::read_range must slice in place");
                    let kept = tables[0].keep().await?;
                    let kept_base = kept.as_ptr() as usize;
                    let (kept_sub, kept_bytes) =
                        kept.read_range(10..26, |slice| (slice.as_ptr() as usize, slice.to_vec()));
                    assert_eq!(
                        kept_sub,
                        kept_base + 10,
                        "Kept::read_range must slice in place"
                    );
                    assert_eq!(sub_bytes, kept_bytes);
                    number(sub_bytes.iter().map(|b| usize::from(*b)).sum())
                }
                _ => {
                    self.table.set(Some(tables[0]));
                    number(0)
                }
            }
        })
    }
}

impl Drop for Careless {
    fn drop(&mut self) {
        if let Some(table) = self.table.take() {
            let read = catch_unwind(AssertUnwindSafe(|| table.read(<[u8]>::len)));
            *READ_AT_CLOSE.lock().unwrap() = Some(read.is_ok());
        }
    }
}

#[test]
fn native_batches_and_kept_tables_have_no_16_mib_or_256_mib_cap() {
    let session = careless();
    // > 16 MiB answer value succeeds on native.
    let large = session.ask("large", vec![]);
    assert_eq!(value(&large).unwrap().text().len(), 18usize << 20);

    // > 16 MiB HTTP request body succeeds on native.
    let post = session.ask("large post", vec![]);
    let (token, req) = session.sent();
    assert_eq!(req.body.unwrap().bytes().len(), 18usize << 20);
    session.replies.give(token, ok(201, ""));
    assert_eq!(value(&post), Ok(Value::Number(201.0)));

    // > 256 MiB kept simultaneously (3 x 96 MiB = 288 MiB) succeeds on native.
    let chunk = Table::new(&vec![7u8; 96usize << 20]);
    let mut kept_calls = Vec::new();
    for _ in 0..3 {
        let (_, ans) = session.ask_with("keep large", vec![], vec![chunk.clone()]);
        kept_calls.push(ans);
    }
    let tokens: Vec<_> = (0..3).map(|_| session.sent().0).collect();
    for token in tokens {
        session.replies.give(token, ok(200, ""));
    }
    for ans in kept_calls {
        assert_eq!(value(&ans), Ok(Value::Number((96usize << 20) as f64)));
    }
    session.carrier.close();
}

#[test]
fn drop_view_runs_once_even_on_refused_batch_and_after_close() {
    static DROPS: AtomicU32 = AtomicU32::new(0);
    struct State {
        views: Vec<abi::View>,
        records: Vec<u8>,
    }
    unsafe extern "C" fn open(_: *const abi::Host) -> *mut c_void {
        Box::into_raw(Box::new(State {
            views: Vec::new(),
            records: Value::list(vec![Value::list(vec![Value::Number(99.0)])]).to_bytes(),
        }))
        .cast()
    }
    unsafe extern "C" fn close(app: *mut c_void) {
        if !app.is_null() {
            drop(unsafe { Box::from_raw(app.cast::<State>()) });
        }
    }
    unsafe extern "C" fn drop_view(handle: u64) {
        DROPS.fetch_add(1, Ordering::Relaxed);
        let ptr = handle as usize as *mut Vec<u8>;
        drop(unsafe { Box::from_raw(ptr) });
    }
    unsafe extern "C" fn turn(app: *mut c_void, _: *const abi::Batch, out: *mut abi::Batch) -> i32 {
        // Emit two borrowed views alongside an invalid work record (unknown kind 99):
        // the carrier must refuse the batch AND still call drop_view once for each view.
        let state = unsafe { &mut *app.cast::<State>() };
        let b1 = Box::into_raw(Box::new(vec![1u8; 32]));
        let b2 = Box::into_raw(Box::new(vec![2u8; 64]));
        state.views.clear();
        state.views.push(abi::View {
            handle: b1 as usize as u64,
            bytes: abi::Bytes {
                data: unsafe { (*b1).as_ptr() },
                length: 32,
            },
        });
        state.views.push(abi::View {
            handle: b2 as usize as u64,
            bytes: abi::Bytes {
                data: unsafe { (*b2).as_ptr() },
                length: 64,
            },
        });
        unsafe {
            (*out).records = abi::Bytes {
                data: state.records.as_ptr(),
                length: state.records.len(),
            };
            (*out).views = state.views.as_ptr();
            (*out).view_count = state.views.len();
        }
        0
    }
    DROPS.store(0, Ordering::Relaxed);
    let mut lib = unsafe { std::ptr::read(bare(open, turn)) };
    lib.close = close;
    lib.drop_view = Some(drop_view);
    let session = Session::new(unsafe { Library::new(Box::leak(Box::new(lib))) }.unwrap());
    assert!(matches!(
        session.get("any", vec![]),
        Err(Failure::Unavailable(_))
    ));
    session.carrier.close();
    assert_eq!(DROPS.load(Ordering::Relaxed), 2);

    // A nonzero work view when drop_view is None must be refused cleanly.
    unsafe extern "C" fn open_no_drop(_: *const abi::Host) -> *mut c_void {
        Box::into_raw(Box::new(State {
            views: Vec::new(),
            records: Value::list(vec![]).to_bytes(),
        }))
        .cast()
    }
    unsafe extern "C" fn turn_no_drop(
        app: *mut c_void,
        _: *const abi::Batch,
        out: *mut abi::Batch,
    ) -> i32 {
        static DATA: [u8; 4] = [1, 2, 3, 4];
        let state = unsafe { &mut *app.cast::<State>() };
        state.views.clear();
        state.views.push(abi::View {
            handle: 7,
            bytes: abi::Bytes {
                data: DATA.as_ptr(),
                length: 4,
            },
        });
        unsafe {
            (*out).records = abi::Bytes {
                data: state.records.as_ptr(),
                length: state.records.len(),
            };
            (*out).views = state.views.as_ptr();
            (*out).view_count = state.views.len();
        }
        0
    }
    let mut lib_no_drop = unsafe { std::ptr::read(bare(open_no_drop, turn_no_drop)) };
    lib_no_drop.close = close;
    let session = Session::new(unsafe { Library::new(Box::leak(Box::new(lib_no_drop))) }.unwrap());
    assert!(matches!(
        session.get("any", vec![]),
        Err(Failure::Unavailable(_))
    ));
    session.carrier.close();
}

fn careless() -> Session {
    let exports = Value::list(vec![]).to_bytes().leak();
    let library = Box::leak(Box::new(app_priv::library::<Careless>(exports, &[])));
    Session::new(unsafe { Library::new(library) }.unwrap())
}

#[test]
fn read_range_slices_in_place_on_native() {
    let session = careless();
    let data: Vec<u8> = (0u8..64).collect();
    let expected: usize = data[10..26].iter().map(|b| usize::from(*b)).sum();
    let (_, sum) = session.ask_with("read range", vec![], vec![Table::new(&data)]);
    assert_eq!(value(&sum), Ok(Value::Number(expected as f64)));
    session.carrier.close();
}

#[test]
fn a_table_that_is_kept_twice_stays_until_both_are_released() {
    let session = careless();
    let table = Table::new(&[1; 100_000]);
    let (_, sum) = session.ask_with("keep twice", vec![], vec![table]);
    session.replies.give(session.sent().0, ok(200, ""));
    assert_eq!(value(&sum), Ok(Value::Number(100_000.0)));
    // A library that released a table too often has failed, and would send again.
    let sent = session.ask("send", vec![]);
    for _ in 0..3 {
        session.replies.give(session.sent().0, ok(200, ""));
    }
    assert_eq!(value(&sent), Ok(Value::Number(3.0)));
    session.carrier.close();
}

#[test]
fn a_kept_table_stays_when_one_of_two_futures_is_dropped() {
    let session = careless();
    let table = Table::new(&[1; 100_000]);
    let (_, sum) = session.ask_with("keep and drop", vec![], vec![table]);
    session.replies.give(session.sent().0, ok(200, ""));
    assert_eq!(value(&sum), Ok(Value::Number(100_000.0)));
    session.carrier.close();
}

#[test]
fn a_call_that_always_has_more_to_do_holds_no_other() {
    let session = careless();
    let spins = session.ask("spin", vec![]);
    assert_eq!(session.get("sign out", vec![]), Ok(Value::Number(0.0)));
    assert!(matches!(value(&spins), Err(Failure::Unavailable(_))));
    let (spin, _spins) = session.ask_with("spin", vec![], vec![]);
    let table = vec![Table::new(&[1])];
    let (_, held) = session.ask_with("hold", vec![], table);
    assert_eq!(value(&held), Ok(Value::Number(0.0)));
    session.carrier.drop_call(spin);
    session.carrier.close();
}

#[test]
fn a_dropped_call_leaves_nothing_behind_that_another_waits_for() {
    let session = careless();
    let (lend, _lent) = session.ask_with("lend", vec![], vec![]);
    let (token, _) = session.sent();
    let borrow = session.ask("borrow", vec![]);
    session.carrier.drop_call(lend);
    assert_eq!(session.stopped(), token);
    assert!(matches!(value(&borrow), Err(Failure::App { code, .. }) if code == "E_NETWORK"));
    session.carrier.close();
}

#[test]
fn a_dropped_call_sends_no_more_of_its_requests() {
    let session = careless();
    let (flood, _flooded) = session.ask_with("flood", vec![], vec![]);
    session.sent();
    session.carrier.drop_call(flood);
    let table = vec![Table::new(&[1])];
    let (_, held) = session.ask_with("hold", vec![], table);
    assert_eq!(value(&held), Ok(Value::Number(0.0)));
    session.carrier.close();
    let sent = session.heard.try_iter();
    assert!(
        sent.filter(|heard| matches!(heard, Heard::Sent(..)))
            .count()
            < 39_999
    );
}

#[test]
fn panics_while_a_library_closes_stay_inside_it() {
    let session = careless();
    let bombs: Vec<_> = (0..3).map(|_| session.ask("bomb", vec![])).collect();
    let table = vec![Table::new(&[1])];
    let (_, held) = session.ask_with("hold", vec![], table);
    assert_eq!(value(&held), Ok(Value::Number(0.0)));
    session.carrier.close();
    for bomb in &bombs {
        assert!(matches!(value(bomb), Err(Failure::Unavailable(_))));
    }
}

#[test]
fn a_reply_takes_one_turn() {
    static TURNS: AtomicU32 = AtomicU32::new(0);
    static LIBRARY: abi::Library = app_priv::library::<Careless>(&[6, 0, 0, 0, 0], &[]);
    unsafe extern "C" fn turn(
        app: *mut c_void,
        events: *const abi::Batch,
        work: *mut abi::Batch,
    ) -> i32 {
        TURNS.fetch_add(1, Ordering::Relaxed);
        unsafe { (LIBRARY.turn)(app, events, work) }
    }
    let library = Box::leak(Box::new(abi::Library { turn, ..LIBRARY }));
    let session = Session::new(unsafe { Library::new(library) }.unwrap());
    let sent = session.ask("send", vec![]);
    for _ in 0..3 {
        session.replies.give(session.sent().0, ok(200, ""));
    }
    assert_eq!(value(&sent), Ok(Value::Number(3.0)));
    session.carrier.close();
    assert_eq!(
        TURNS.load(Ordering::Relaxed),
        4,
        "one for the call and one for each reply"
    );
}

#[test]
fn a_library_that_fills_every_batch_still_closes() {
    static WORK: OnceLock<Vec<u8>> = OnceLock::new();
    static TURNS: AtomicU32 = AtomicU32::new(0);
    unsafe extern "C" fn open(_: *const abi::Host) -> *mut c_void {
        std::ptr::dangling_mut()
    }
    unsafe extern "C" fn turn(_: *mut c_void, _: *const abi::Batch, out: *mut abi::Batch) -> i32 {
        let keep = [
            Value::Number(f64::from(abi::work::KEEP)),
            Value::Number(1.0),
        ];
        let keeps = vec![Value::list(keep.to_vec()); 4_096];
        let work = WORK.get_or_init(|| Value::list(keeps).to_bytes());
        TURNS.fetch_add(1, Ordering::Relaxed);
        unsafe {
            (*out).records = abi::Bytes {
                data: work.as_ptr(),
                length: work.len(),
            };
        }
        0
    }
    let session = Session::new(unsafe { Library::new(bare(open, turn)) }.unwrap());
    let (_, asked) = session.ask_with("any", vec![], vec![Table::new(&[1])]);
    while TURNS.load(Ordering::Relaxed) < 3 {
        assert!(waits(&asked));
    }
    let (tell, closed) = channel();
    std::thread::spawn(move || {
        session.carrier.close();
        tell.send(()).unwrap();
    });
    closed.recv_timeout(LONG).expect("it closed");
    assert!(matches!(value(&asked), Err(Failure::Unavailable(_))));
}

#[test]
fn a_library_gives_each_function_that_it_exports() {
    let export = |name: &str| {
        let kind = Value::Number(f64::from(abi::export::FUNCTION));
        Value::list(vec![kind, Value::str(name), Value::str("types")])
    };
    let exports = Value::list(vec![export("one"), export("two")]);
    let exports = exports.to_bytes().leak();
    static ONE: [app_priv::Function; 1] = [app_priv::Function(std::ptr::null())];
    for functions in [&[][..], &ONE] {
        let library = app_priv::library::<Careless>(exports, functions);
        assert!(unsafe { Library::new(Box::leak(Box::new(library))) }.is_err());
    }
}

#[test]
fn a_table_cannot_be_read_while_the_library_closes() {
    let session = careless();
    let (_, held) = session.ask_with("hold", vec![], vec![Table::new(&[1; 64])]);
    assert_eq!(value(&held), Ok(Value::Number(0.0)));
    session.carrier.close();
    assert_eq!(READ_AT_CLOSE.lock().unwrap().take(), Some(false));
}

#[test]
fn many_calls_at_once_can_each_send_several_requests() {
    let session = careless();
    let calls: Vec<_> = (0..4_000).map(|_| session.ask("burst", vec![])).collect();
    for _ in 0..5 * calls.len() {
        session.replies.give(session.sent().0, ok(200, ""));
    }
    for call in &calls {
        assert_eq!(value(call), Ok(Value::Number(5.0)));
    }
    session.carrier.close();
}

#[test]
fn work_that_is_not_allowed_ends_the_library_before_any_of_it_happens() {
    let c = unsafe { Library::new(exact_library_notes_c(&abi::Platform::NONE)) }.unwrap();
    for how in 0..=14 {
        let session = Session::new(c.clone());
        let failed = session.get("misbehave", vec![Value::Number(f64::from(how))]);
        assert!(
            matches!(failed, Err(Failure::Unavailable(_))),
            "{how}: {failed:?}"
        );
        assert!(session.heard.try_recv().is_err(), "{how} sent a request");
        assert_eq!(session.get("count", vec![]), Ok(count(1, true)));
        session.carrier.close();
    }
}

unsafe extern "C" fn nothing(_: *mut c_void) {}

/// A table with no exports, whose turns run `turn`.
fn bare(
    open: unsafe extern "C" fn(*const abi::Host) -> *mut c_void,
    turn: unsafe extern "C" fn(*mut c_void, *const abi::Batch, *mut abi::Batch) -> i32,
) -> &'static abi::Library {
    let exports = Value::list(vec![]).to_bytes().leak();
    Box::leak(Box::new(abi::Library {
        version: abi::VERSION,
        size: size_of::<abi::Library>() as u32,
        exports: abi::Bytes {
            data: exports.as_ptr(),
            length: exports.len(),
        },
        functions: std::ptr::null(),
        function_count: 0,
        open,
        turn,
        release: nothing,
        close: nothing,
        drop_view: None,
    }))
}

#[test]
fn a_thread_that_outlives_its_library_can_still_wake_exact() {
    type Wake = unsafe extern "C" fn(*mut c_void, u64);
    static HOST: Mutex<Option<(u64, usize, Wake)>> = Mutex::new(None);
    unsafe extern "C" fn open(host: *const abi::Host) -> *mut c_void {
        let host = unsafe { *host };
        *HOST.lock().unwrap() = Some((host.opening, host.context as usize, host.wake));
        std::ptr::null_mut()
    }
    unsafe extern "C" fn turn(_: *mut c_void, _: *const abi::Batch, _: *mut abi::Batch) -> i32 {
        1
    }
    let session = Session::new(unsafe { Library::new(bare(open, turn)) }.unwrap());
    assert!(session.get("any", vec![]).is_err());
    let (opening, context, wake) = HOST.lock().unwrap().unwrap();
    unsafe { wake(context as *mut c_void, opening) };
    session.carrier.close();
    unsafe { wake(context as *mut c_void, opening) };
}

#[test]
fn a_turn_that_never_ends_does_not_hold_the_session() {
    static GATE: Mutex<()> = Mutex::new(());
    static INSIDE: Mutex<Option<Sender<()>>> = Mutex::new(None);
    unsafe extern "C" fn open(_: *const abi::Host) -> *mut c_void {
        std::ptr::dangling_mut()
    }
    unsafe extern "C" fn stuck(_: *mut c_void, _: *const abi::Batch, _: *mut abi::Batch) -> i32 {
        let inside = INSIDE.lock().unwrap().take();
        inside.unwrap().send(()).unwrap();
        drop(GATE.lock());
        1
    }
    let (inside, entered) = channel();
    *INSIDE.lock().unwrap() = Some(inside);
    let gate = GATE.lock().unwrap();
    let session = Session::new(unsafe { Library::new(bare(open, stuck)) }.unwrap());
    let any = session.ask("any", vec![]);
    entered.recv_timeout(LONG).unwrap();
    drop(session);
    assert!(waits(&any));
    drop(gate);
    assert!(value(&any).is_err());
}

#[test]
fn another_version_is_refused() {
    unsafe extern "C" fn open(_: *const abi::Host) -> *mut c_void {
        std::ptr::null_mut()
    }
    unsafe extern "C" fn turn(_: *mut c_void, _: *const abi::Batch, _: *mut abi::Batch) -> i32 {
        0
    }
    let mut table = unsafe { std::ptr::read(bare(open, turn)) };
    table.version += 1;
    let refused = unsafe { Library::new(&table) };
    assert!(refused.is_err_and(|why| why.contains("version 2")));
    assert!(unsafe { Library::new(std::ptr::null()) }.is_err());
}
