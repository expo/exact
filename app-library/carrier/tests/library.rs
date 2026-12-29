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
    ffi::c_void,
    future::{poll_fn, Future},
    mem::offset_of,
    rc::Rc,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{channel, Receiver, Sender},
        Mutex,
    },
    time::Duration,
};

/// Only stops a test that hangs.
const LONG: Duration = Duration::from_secs(60);

fn libraries() -> [(&'static str, Library); 2] {
    let rust = unsafe { Library::new(exact_library_notes_rust()) };
    let c = unsafe { Library::new(exact_library_notes_c()) };
    [("Rust", rust.unwrap()), ("C", c.unwrap())]
}

/// Runs a test on both libraries at once.
fn each(test: impl Fn(&str, Library) + Sync) {
    std::thread::scope(|scope| {
        for (language, library) in libraries() {
            let test = &test;
            scope.spawn(move || test(language, library));
        }
    });
}

/// A server that answers when the test says so.
enum Heard {
    Sent(Token, Request),
    Stopped(Token),
}

struct Server(Sender<Heard>);

impl Services for Server {
    fn send(&mut self, token: Token, request: Request) {
        let _ = self.0.send(Heard::Sent(token, request));
    }
    fn stop(&mut self, token: Token) {
        let _ = self.0.send(Heard::Stopped(token));
    }
}

struct Session {
    carrier: Carrier,
    replies: Replies,
    heard: Receiver<Heard>,
}

impl Session {
    fn new(library: Library) -> Self {
        let (tell, heard) = channel();
        let (give, given) = channel();
        let carrier = Carrier::start(library, |replies| {
            give.send(replies).unwrap();
            Server(tell)
        });
        Self {
            carrier,
            replies: given.recv().unwrap(),
            heard,
        }
    }

    fn ask(&self, source: &str, args: Vec<Value>) -> Receiver<Answer> {
        self.ask_with(source, args, Vec::new()).1
    }

    fn ask_with(
        &self,
        source: &str,
        args: Vec<Value>,
        tables: Vec<Table>,
    ) -> (u64, Receiver<Answer>) {
        let (answer, answered) = channel();
        let args = Value::list(args).to_bytes();
        let id = self.carrier.ask(source, args, tables, move |value| {
            let _ = answer.send(value);
        });
        (id, answered)
    }

    fn get(&self, source: &str, args: Vec<Value>) -> Result<Value, Failure> {
        value(&self.ask(source, args))
    }

    fn sent(&self) -> (Token, Request) {
        match self.heard.recv_timeout(LONG).unwrap() {
            Heard::Sent(token, request) => (token, request),
            Heard::Stopped(token) => panic!("{token:?} was stopped"),
        }
    }

    fn stopped(&self) -> Token {
        match self.heard.recv_timeout(LONG).unwrap() {
            Heard::Sent(_, request) => panic!("{request:?} was sent"),
            Heard::Stopped(token) => token,
        }
    }
}

fn value(answered: &Receiver<Answer>) -> Result<Value, Failure> {
    let answer = answered.recv_timeout(LONG).expect("an answer");
    answer.map(|bytes| Value::from_bytes(&bytes).unwrap())
}

fn waits(answered: &Receiver<Answer>) -> bool {
    matches!(
        answered.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    )
}

fn ok(status: u16, body: &str) -> Reply {
    Ok((status, Table::new(body.as_bytes())))
}

fn note(status: u16, body: &str) -> Value {
    Value::record(vec![Value::Number(f64::from(status)), Value::str(body)])
}

fn count(count: u32, after_failure: bool) -> Value {
    Value::record(vec![
        Value::Number(f64::from(count)),
        Value::Bool(after_failure),
    ])
}

/// Orders with the index of the one whose value is the highest, and the sum over the active ones.
fn orders(rows: u32) -> (Table, Best) {
    let layout = SlabLayout::from_fields(
        None,
        vec![
            ("price".into(), ColumnKind::F64, false),
            ("quantity".into(), ColumnKind::F64, false),
            ("active".into(), ColumnKind::Bool, false),
            ("name".into(), ColumnKind::String, false),
        ],
    )
    .unwrap();
    let mut best = Best::default();
    let mut most = 0.0;
    let mut random = 1u32;
    let row = |row| {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let price = f64::from(random >> 16);
        let quantity = f64::from(random >> 8 & 0xff);
        let active = random >> 31 == 1;
        if active {
            best.total += price * quantity;
            if best.active == 0 || price * quantity > most {
                (most, best.row) = (price * quantity, row);
            }
            best.active += 1;
        }
        Value::record(vec![
            Value::Number(price),
            Value::Number(quantity),
            Value::Bool(active),
            Value::str(&format!("order {row}")),
        ])
    };
    let rows: Vec<_> = (0..rows).map(row).collect();
    let bytes = encode_rows(&rows, &layout, StringOffsetUnit::Utf8Bytes).unwrap();
    (Table::new(&bytes), best)
}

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
        offset_of!(abi::Library, open),
        offset_of!(abi::Library, turn),
        offset_of!(abi::Library, release),
        offset_of!(abi::Library, close),
    ];
    assert_eq!(header[..length], rust);
}

#[test]
fn a_library_offers_what_the_plan_takes_or_is_refused() {
    each(|_, library| {
        let export = |name: &str, digest: &str| Export {
            function: name == "best",
            name: name.into(),
            digest: digest.into(),
        };
        let taken: Vec<_> = SOURCES
            .iter()
            .chain(&["best"])
            .map(|name| export(name, TYPES))
            .collect();
        library.offers(&taken).unwrap();
        library.offers(&[]).unwrap();
        assert!(library.offers(&[export("count", "notes-2")]).is_err());
        assert!(library.offers(&[export("absent", TYPES)]).is_err());
        assert!(library.function("best", "notes-2").is_none());
        assert!(library.function("count", TYPES).is_none());
    });
}

#[test]
fn a_direct_function_reads_a_table_where_it_lies() {
    let (table, expected) = orders(4_096);
    each(|language, library| {
        let best = library.function("best", TYPES).unwrap();
        let best: BestFunction = unsafe { std::mem::transmute(best) };
        let bytes = table.bytes();
        let view = abi::View {
            handle: 1,
            bytes: abi::Bytes {
                data: bytes.as_ptr(),
                length: bytes.len(),
            },
        };
        let mut found = Best::default();
        assert_eq!(unsafe { best(&view, &mut found) }, 0);
        assert_eq!(found, expected, "{language}");
    });
}

#[test]
fn a_write_waits_for_its_reply_and_delays_no_other_call() {
    each(|language, library| {
        let session = Session::new(library);
        let added = session.ask("addNote", vec![Value::str("Milk")]);
        let (token, request) = session.sent();
        assert_eq!(request.method, "POST");
        assert_eq!(request.body.unwrap().bytes(), b"Milk");

        assert_eq!(
            session.get("count", vec![]),
            Ok(count(1, false)),
            "{language}"
        );
        let read = session.ask("readNotes", vec![]);
        let (second, _) = session.sent();
        session.replies.give(second, ok(200, "[]"));
        assert_eq!(value(&read), Ok(note(200, "[]")));
        assert!(waits(&added));

        session.replies.give(token, ok(201, "Milk"));
        assert_eq!(value(&added), Ok(note(201, "Milk")));
        // The same reply again finds nobody.
        session.replies.give(token, ok(201, "Milk"));
        assert_eq!(session.get("count", vec![]), Ok(count(2, false)));

        let refused = session.ask("readNotes", vec![]);
        session
            .replies
            .give(session.sent().0, Err("no route".into()));
        let failed = Failure::App {
            code: "E_NETWORK".into(),
            message: "no route".into(),
        };
        assert_eq!(value(&refused), Err(failed));
        let empty = session.get("addNote", vec![Value::str("")]);
        assert!(matches!(empty, Err(Failure::App { code, .. }) if code == "E_EMPTY"));
        session.carrier.close();
    });
}

#[test]
fn a_library_that_ends_during_a_write_never_loses_or_repeats_it() {
    each(|language, library| {
        let session = Session::new(library);
        let added = session.ask("addNote", vec![Value::str("Milk")]);
        let (write, _) = session.sent();
        let read = session.ask("readNotes", vec![]);
        let (reading, _) = session.sent();
        let crashed = session.ask("crash", vec![]);
        assert!(
            matches!(value(&crashed), Err(Failure::Unavailable(_))),
            "{language}"
        );
        assert!(matches!(value(&added), Err(Failure::Unknown(_))));
        assert!(matches!(value(&read), Err(Failure::Unavailable(_))));
        assert_eq!([session.stopped(), session.stopped()], [write, reading]);

        // The new library knows that the state is gone, and hears nothing of the old one.
        assert_eq!(session.get("count", vec![]), Ok(count(1, true)));
        let read = session.ask("readNotes", vec![]);
        let (reading, _) = session.sent();
        session.replies.give(write, ok(201, "Milk"));
        assert_eq!(session.get("count", vec![]), Ok(count(2, true)));
        assert!(
            waits(&read),
            "a reply to the old library's request 1 is not one to this request 1"
        );
        session.replies.give(reading, ok(200, "[]"));
        assert_eq!(value(&read), Ok(note(200, "[]")));

        // The reply came, and the library ended before it could say so.
        let added = session.ask("addThenCrash", vec![Value::str("Eggs")]);
        session.replies.give(session.sent().0, ok(201, "Eggs"));
        assert!(matches!(value(&added), Err(Failure::Unknown(_))));
        assert_eq!(session.get("count", vec![]), Ok(count(1, true)));
        assert!(session.heard.try_recv().is_err(), "nothing was sent again");
        session.carrier.close();
    });
}

/// How often a server hears one write if the app asks again after each failure that `again` allows.
fn writes(library: Library, again: fn(&Failure) -> bool) -> u32 {
    let session = Session::new(library);
    let mut writes = 0;
    loop {
        let added = session.ask("addThenCrash", vec![Value::str("Eggs")]);
        session.replies.give(session.sent().0, ok(201, "Eggs"));
        writes += 1;
        let failure = value(&added).unwrap_err();
        // A library that fails twice before it answers stays closed.
        assert_eq!(session.get("count", vec![]), Ok(count(1, true)));
        if !again(&failure) || writes == 2 {
            return writes;
        }
    }
}

#[test]
fn seeded_a_retry_after_an_unknown_outcome_writes_twice() {
    each(|_, library| {
        assert_eq!(
            writes(library.clone(), |why| matches!(
                why,
                Failure::Unavailable(_)
            )),
            1
        );
        assert_eq!(writes(library, |_| true), 2);
    });
}

#[test]
fn a_library_that_fails_twice_before_it_answers_stays_closed() {
    each(|_, library| {
        let session = Session::new(library);
        for _ in 0..3 {
            assert!(matches!(
                session.get("crash", vec![]),
                Err(Failure::Unavailable(_))
            ));
        }
        assert!(matches!(
            session.get("count", vec![]),
            Err(Failure::Unavailable(_))
        ));
        session.carrier.close();
    });
}

#[test]
fn it_closes_while_its_thread_reads_a_kept_table_and_wakes_exact() {
    let (table, _) = orders(512);
    each(|language, library| {
        for _ in 0..200 {
            // Only Exact holds this copy.
            let table = Table::new(table.bytes());
            let session = Session::new(library.clone());
            let arguments = vec![Value::Number(0.0)];
            let (_, sum) = session.ask_with("sum", arguments, vec![table]);
            assert_eq!(
                session.get("count", vec![]),
                Ok(count(1, false)),
                "{language}"
            );
            session.carrier.close();
            assert!(matches!(value(&sum), Err(Failure::Unavailable(_))));
        }
    });
}

#[test]
fn a_thread_answers_from_a_kept_table() {
    let (table, best) = orders(4_096);
    each(|_, library| {
        let session = Session::new(library);
        let (_, sum) = session.ask_with("sum", vec![Value::Number(20.0)], vec![table.clone()]);
        assert_eq!(value(&sum), Ok(Value::Number(best.total)));
        session.carrier.close();
    });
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

#[test]
fn two_sessions_share_no_state() {
    each(|_, library| {
        let sessions = [Session::new(library.clone()), Session::new(library)];
        let one = sessions[0].ask("addNote", vec![Value::str("one")]);
        let two = sessions[1].ask("addNote", vec![Value::str("two")]);
        let tokens = [sessions[0].sent().0, sessions[1].sent().0];
        for round in 1..=50 {
            for session in &sessions {
                assert_eq!(session.get("count", vec![]), Ok(count(round, false)));
            }
        }
        assert!(sessions[0].get("crash", vec![]).is_err());
        sessions[1].replies.give(tokens[1], ok(201, "two"));
        assert_eq!(value(&two), Ok(note(201, "two")));
        assert!(matches!(value(&one), Err(Failure::Unknown(_))));
        assert_eq!(sessions[0].get("count", vec![]), Ok(count(1, true)));
        assert_eq!(sessions[1].get("count", vec![]), Ok(count(51, false)));
    });
}

#[test]
fn an_app_closes_its_own_library() {
    each(|_, library| {
        let session = Session::new(library);
        assert_eq!(session.get("count", vec![]), Ok(count(1, false)));
        let added = session.ask("addNote", vec![Value::str("Milk")]);
        session.sent();
        assert_eq!(session.get("signOut", vec![]), Ok(Value::Unit));
        assert!(matches!(value(&added), Err(Failure::Unknown(_))));
        assert_eq!(session.get("count", vec![]), Ok(count(1, false)));
        session.carrier.close();
    });
}

#[test]
fn a_dropped_call_gets_no_answer_and_stops_its_request() {
    each(|_, library| {
        let session = Session::new(library);
        let (id, read) = session.ask_with("readNotes", vec![], vec![]);
        let (token, _) = session.sent();
        session.carrier.drop_call(id);
        assert_eq!(session.stopped(), token);
        session.replies.give(token, ok(200, "[]"));
        assert_eq!(session.get("count", vec![]), Ok(count(1, false)));
        assert!(read.recv().is_err(), "its answer was dropped, not called");

        // The reply and the drop come in one batch, and the library answers before it sees the drop.
        let (id, read) = session.ask_with("readNotes", vec![], vec![]);
        let (token, _) = session.sent();
        let (inside, entered) = channel();
        let (open, gate) = channel::<()>();
        let none = Value::list(vec![]).to_bytes();
        session.carrier.ask("count", none, vec![], move |_| {
            inside.send(()).unwrap();
            let _ = gate.recv();
        });
        entered.recv_timeout(LONG).unwrap();
        session.replies.give(token, ok(200, "[]"));
        session.carrier.drop_call(id);
        drop(open);
        assert!(read.recv().is_err());
        session.carrier.close();
    });
}

#[test]
fn work_that_is_not_allowed_ends_the_library_before_any_of_it_happens() {
    let c = unsafe { Library::new(exact_library_notes_c()) }.unwrap();
    for how in 0..=7 {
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
