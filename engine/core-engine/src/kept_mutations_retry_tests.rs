use super::*;

struct Unready {
    ready: Arc<std::sync::atomic::AtomicBool>,
    loaded: mpsc::Sender<bool>,
    memory: Memory,
}
impl Records for Unready {
    fn load(&mut self) -> std::io::Result<Vec<(String, String)>> {
        let result = if self.ready.load(Ordering::SeqCst) {
            self.memory.load()
        } else {
            Err(std::io::ErrorKind::PermissionDenied.into())
        };
        self.loaded.send(result.is_ok()).unwrap();
        result
    }
    fn save(&mut self, id: &str, text: &str) -> std::io::Result<()> {
        self.memory.save(id, text)
    }
    fn remove(&mut self, id: &str) -> std::io::Result<()> {
        self.memory.remove(id)
    }
    fn random(&mut self) -> std::io::Result<[u8; 16]> {
        self.memory.random()
    }
}
#[test]
fn a_press_retries_an_unreadable_store_now() {
    for sends in [false, true] {
        let memory = Memory::new(383);
        let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (loaded, reads) = mpsc::channel();
        let source = APP.replace("  action buy:", "  action wake:\n    result = \"pressed\"\n  action buy:")
            .replace("    text result", "    column:\n      text result\n      button \"Buy\" testId=\"buy\" press=buy\n      button \"Wake\" testId=\"wake\" press=wake");
        let shared = ExactApp::new(contract::compile(&source).unwrap());
        shared.set_kept_store(Box::new(Unready {
            memory: memory.clone(),
            ready: ready.clone(),
            loaded,
        }));
        let mut w = Window::new(
            shared.clone(),
            1,
            Arc::new(AtomicI64::new(1_800_000_000_000)),
        );
        assert!(!reads.recv_timeout(Duration::from_secs(5)).unwrap());
        assert!(!reads.recv_timeout(Duration::from_secs(5)).unwrap());
        ready.store(true, Ordering::SeqCst);
        let Answered::Node(Some(node)) = w
            .engine
            .sync(Question::Find {
                test_id: if sends { "buy" } else { "wake" }.into(),
            })
            .unwrap()
        else {
            panic!("press is missing")
        };
        assert_eq!(w.engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(w.engine.run(), Verdict::Accepted);
        assert!(reads
            .recv_timeout(Duration::from_millis(1500))
            .expect("the press does not restart the read"));
        w.until(|_| {
            shared
                .kept_mutations
                .0
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|r| r.launched)
        });
        w.action("buy");
        assert!(durable_start(&memory, &w.work()));
    }
}

const SHOWN: &str = "  source orders() -> Order:\n    get \"/orders\"\n";
fn refreshing() -> Arc<ExactApp> {
    let source = APP
        .replace("component App:", &format!("{SHOWN}component App:"))
        .replace(
            "  state result",
            "  resource shown = shop.orders() as shape Order else empty(id=\"\")\n  state result",
        )
        .replace("    keep 5m", "    keep 5m\n    refreshes shown")
        .replace("    text result", "    text \"${result} ${shown.id}\"");
    app(&source, &Memory::new(7))
}

/// The server may have applied a lost write, so only another read can show it.
#[test]
fn a_lost_operation_asks_its_resources_again() {
    let clock = Arc::new(AtomicI64::new(1_800_000_000_000));
    let mut w = Window::new(refreshing(), 1, clock);
    let first = w.work();
    assert_eq!(first.method, "GET");
    w.engine
        .deliver_reply(&first.capability, reply(r#"{"id":"old"}"#));
    w.action("buy");
    let buy = w.work();
    let unanswered = Reply::Failed {
        kind: FailureKind::Network,
        message: "lost".into(),
    };
    w.engine.deliver_reply(&buy.capability, unanswered);
    w.action("forget");
    w.until(|e| state(e) == "lost");
    assert_eq!(w.work().method, "GET");
    assert_eq!(result(&w.engine), "", "a lost operation ran a handler");
}

#[test]
fn a_new_send_clears_the_refusal_of_the_last_one() {
    let clock = Arc::new(AtomicI64::new(1_800_000_000_000));
    let mut w = Window::new(app(APP, &Memory::new(11)), 1, clock);
    let failed = |w: &Window| {
        let session = w.engine.session.as_ref().unwrap();
        session.mutation_snapshot("bought").unwrap().1 != exact_plan::Value::NONE
    };
    w.action("buy");
    let refused = w.work();
    let answer = Reply::Response {
        status: 422,
        headers: vec![],
        body: vec![],
    };
    w.engine.deliver_reply(&refused.capability, answer);
    w.until(|e| result(e) == "error");
    assert!(failed(&w));
    w.action("buy");
    assert!(!failed(&w), "the press keeps the old failure");
    w.work();
    assert!(!failed(&w), "the open send shows the old failure");
}

/// An ignored press or a second `none` changes no operation, so nothing would correct the flag.
#[test]
fn an_open_operation_stays_pending_through_presses_it_ignores() {
    let clock = Arc::new(AtomicI64::new(1_800_000_000_000));
    let mut w = Window::new(app(&closing(), &Memory::new(13)), 1, clock);
    w.action("buy");
    w.work();
    for (press, phase) in [
        ("buy", "sending"),
        ("forget", "closing"),
        ("forget", "closing"),
        ("buy", "closing"),
    ] {
        w.action(press);
        assert_eq!(state(&w.engine), phase, "{press}");
        let session = w.engine.session.as_ref().unwrap();
        let (pending, _) = session.mutation_snapshot("bought").unwrap();
        assert_eq!(pending, exact_plan::Value::Bool(true), "{press} {phase}");
    }
}

/// The answer of the first send lands while the second is open, and leaves with its operation.
#[test]
fn a_refusal_in_a_queue_stays_visible() {
    let clock = Arc::new(AtomicI64::new(1_800_000_000_000));
    let source = APP.replace("as shape Order\n", "as shape Order queue\n");
    let memory = Memory::new(19);
    let mut w = Window::new(app(&source, &memory), 1, clock);
    w.action("buy");
    w.action("buy");
    let first = w.work();
    w.engine
        .deliver_reply(&first.capability, reply(r#"{"id":"first"}"#));
    let second = w.work();
    let refusal = Reply::Response {
        status: 422,
        headers: vec![],
        body: vec![],
    };
    w.engine.deliver_reply(&second.capability, refusal);
    w.until(|e| {
        let bought = e.session.as_ref().unwrap().slot_by_name("bought");
        result(e) == "error" && bought == Some(&exact_plan::Value::NONE)
    });
    let session = w.engine.session.as_ref().unwrap();
    let (pending, failure) = session.mutation_snapshot("bought").unwrap();
    assert_eq!(pending, exact_plan::Value::Bool(false));
    assert_ne!(failure, exact_plan::Value::NONE);
}
