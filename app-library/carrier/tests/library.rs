//! The same tests over the same small app in Rust and in C (LLP 1279, step 1).
use exact_app::{http, Answering, App};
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
        size_of::<abi::Platform>(),
        offset_of!(abi::Platform, class_loader),
        abi::limit::RECORDS,
        abi::limit::BYTES,
    ];
    assert_eq!(header[..length], rust);
}

#[test]
fn a_reply_runs_one_of_the_calls_that_wait() {
    static POLLS: AtomicU32 = AtomicU32::new(0);
    struct Waiting;
    impl App for Waiting {
        fn open(_: bool) -> Self {
            Self
        }
        fn call(
            self: Rc<Self>,
            _: &str,
            _: Vec<exact_app::Value>,
            _: Vec<exact_app::Table>,
        ) -> Answering {
            let mut reply = Box::pin(http::get("https://notes.test/").send());
            Box::pin(poll_fn(move |context| {
                POLLS.fetch_add(1, Ordering::Relaxed);
                let reply = reply.as_mut().poll(context);
                reply.map(|reply| reply.map(|_| exact_app::Value::Unit))
            }))
        }
    }
    let exports = Value::list(vec![]).to_bytes().leak();
    let library = Box::leak(Box::new(exact_app::library::<Waiting>(exports, &[])));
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
    table: Cell<Option<exact_app::Table>>,
    lent: RefCell<Option<Answering>>,
}

struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("the test asked for it");
    }
}

impl App for Careless {
    fn open(_: bool) -> Self {
        Self::default()
    }

    fn call(
        self: Rc<Self>,
        source: &str,
        args: Vec<exact_app::Value>,
        tables: Vec<exact_app::Table>,
    ) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            let number = |n: usize| Ok(exact_app::Value::Number(n as f64));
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
                "large" => Ok(exact_app::Value::Text("x".repeat(abi::limit::BYTES))),
                "as large as a batch" => {
                    let Some(exact_app::Value::Number(less)) = args.first() else {
                        unreachable!("the test passes a number")
                    };
                    let text = "x".repeat(abi::limit::BYTES - *less as usize);
                    Ok(exact_app::Value::Text(text))
                }
                "large post" => {
                    let body = vec![0; abi::limit::BYTES];
                    let sent = http::post("https://notes.test/", body).send().await;
                    number(usize::from(sent.is_err()))
                }
                "lend" => {
                    let mut reply: Answering = Box::pin(async {
                        let reply = http::get("https://notes.test/").send().await;
                        reply.map(|_| exact_app::Value::Unit)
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

/// A batch has some bytes of its own around its one answer.
#[test]
fn an_answer_that_no_batch_can_hold_fails_at_every_size() {
    let session = careless();
    let answers =
        (80..112).map(|less| session.ask("as large as a batch", vec![Value::Number(less.into())]));
    let sent = answers
        .map(|answer| value(&answer).is_ok())
        .collect::<Vec<_>>();
    assert!(!sent[0] && sent[31] && sent.is_sorted(), "{sent:?}");
    session.carrier.close();
}

fn careless() -> Session {
    let exports = Value::list(vec![]).to_bytes().leak();
    let library = Box::leak(Box::new(exact_app::library::<Careless>(exports, &[])));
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
fn work_that_no_batch_can_hold_fails_alone() {
    let session = careless();
    let large = session.ask("large", vec![]);
    let post = session.ask("large post", vec![]);
    assert!(matches!(value(&large), Err(Failure::App { code, .. }) if code == "E_TOO_LARGE"));
    assert_eq!(value(&post), Ok(Value::Number(1.0)));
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
    static LIBRARY: abi::Library = exact_app::library::<Careless>(&[6, 0, 0, 0, 0], &[]);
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
        let keeps = vec![Value::list(keep.to_vec()); abi::limit::RECORDS];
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
    static ONE: [exact_app::Function; 1] = [exact_app::Function(std::ptr::null())];
    for functions in [&[][..], &ONE] {
        let library = exact_app::library::<Careless>(exports, functions);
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
