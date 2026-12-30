//! Per-session live Rust queries (LLP 1231.000 D28).
use crate::{
    answer::{Mail, Mailbox},
    Answer, Calls,
};
use exact_engine_api::{CallFailure, Reply};
use exact_engine_carrier::{Asked, Carrier, Heard, SourceHost, While};
use exact_plan::Value;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc, Condvar, Mutex, Weak,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_LINE: u64 = 16 << 20;
const MAX_ARGS: usize = 256 << 10;
const MAX_QUEUE: usize = 32;
const DEADLINE: Duration = Duration::from_secs(8);
const DRAIN: Duration = Duration::from_millis(150);
const CLOSING: Duration = Duration::from_millis(20);

struct Request {
    call: Asked,
    answer: Answer,
}

enum Next {
    Query(Request),
    Reread,
}

#[derive(Default)]
struct Queue {
    requests: Mutex<Option<VecDeque<Request>>>,
    /// The query that runs, while its window waits for it. Lock `requests` first.
    running: Mutex<Option<u64>>,
    wake: Condvar,
    /// The source asks to be read again.
    woken: AtomicBool,
    #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
    probe: Option<Probe>,
}

#[cfg(feature = "query-needs")]
mod secrets;
#[cfg(feature = "query-needs")]
pub use secrets::Kept;

/// Serves the needs of the queries, on the supervisor's thread.
pub type Needs = Box<dyn SourceHost + Send>;

pub struct Queries(Arc<Queue>);

impl Queries {
    pub fn start(file: PathBuf, host: Needs) -> Result<(Self, thread::JoinHandle<()>), String> {
        Self::spawn(file, host, Queue::default())
    }

    #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
    pub(crate) fn observed(
        file: PathBuf,
        probe: Probe,
    ) -> Result<(Self, thread::JoinHandle<()>), String> {
        Self::spawn(
            file,
            Box::new(exact_engine_carrier::Nothing),
            Queue {
                probe: Some(probe),
                ..Default::default()
            },
        )
    }

    fn spawn(
        file: PathBuf,
        host: Needs,
        initial: Queue,
    ) -> Result<(Self, thread::JoinHandle<()>), String> {
        Self::worker(initial, move |owner| supervise(&file, host, owner))
    }

    /// A packaged runner links its source directly. Construct it on the worker
    /// only after the first request, so verifying a package runs no app code.
    #[cfg(feature = "linked-queries")]
    pub fn linked<D: exact_data_seam::DataSource>(
        make: impl FnOnce() -> D + Send + 'static,
    ) -> Result<Self, String> {
        Self::linked_with(make, exact_engine_carrier::Nothing)
    }

    /// Serve each need only while the window waits for this call.
    #[cfg(feature = "linked-queries")]
    pub fn linked_with<D: exact_data_seam::DataSource>(
        make: impl FnOnce() -> D + Send + 'static,
        mut host: impl SourceHost + Send + 'static,
    ) -> Result<Self, String> {
        Self::worker(Queue::default(), move |owner| {
            let Some(Next::Query(first)) = owner.next() else {
                return;
            };
            let mailbox = Arc::downgrade(first.answer.mailbox());
            let waking = Arc::downgrade(&owner);
            // Close the queue even if the app panics in its constructor.
            let _close = Queries(owner.clone());
            let mut source = exact_engine_carrier::Waking::new(make(), move || {
                if let Some(queue) = waking.upgrade() {
                    queue.reread();
                }
            });
            let mut first = Some(Next::Query(first));
            while let Some(work) = first.take().or_else(|| owner.next()) {
                match work {
                    Next::Query(Request { call, answer }) => {
                        if !owner.waits_for(call.key) {
                            answer.discard();
                            continue;
                        }
                        let reply = source.answer_with(
                            &call.source,
                            &call.args,
                            &mut While(&mut host, &|| owner.waits_for(call.key)),
                        );
                        if !owner.waits_for(call.key) {
                            answer.discard();
                        } else if let Reply::Called(result) = reply {
                            answer.complete(result);
                        }
                    }
                    Next::Reread => {
                        if let Some(mail) = mailbox.upgrade() {
                            mail.put(Mail::Reread);
                        }
                    }
                }
            }
        })
        .map(|(queries, _)| queries)
    }

    fn worker(
        initial: Queue,
        run: impl FnOnce(Arc<Queue>) + Send + 'static,
    ) -> Result<(Self, thread::JoinHandle<()>), String> {
        let queue = Arc::new(Queue {
            requests: Mutex::new(Some(VecDeque::new())),
            ..initial
        });
        let owner = queue.clone();
        let supervisor = thread::Builder::new()
            .name("exact-queries".into())
            .spawn(move || run(owner))
            .map_err(|e| e.to_string())?;
        Ok((Self(queue), supervisor))
    }
}

impl Drop for Queries {
    fn drop(&mut self) {
        #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
        if let Some(probe) = &self.0.probe {
            probe.retire();
        }
        self.0.requests.lock().unwrap().take();
        self.0.wake.notify_one();
    }
}

impl Calls for Queries {
    fn cancellable() -> bool {
        true
    }

    fn cancel(&mut self, key: u64) {
        if let Some(queue) = self.0.requests.lock().unwrap().as_mut() {
            if let Some(index) = queue.iter().position(|r| r.call.key == key) {
                queue.remove(index).unwrap().answer.discard();
            }
            self.0.running.lock().unwrap().take_if(|k| *k == key);
        }
    }

    fn call(&mut self, source: &str, args: &[Value], answer: Answer) {
        let mut bytes = exact_plan::bytes::Writer::default();
        Value::List(args.to_vec().into()).encode(&mut bytes);
        let call = Asked {
            key: answer.key(),
            source: source.to_owned(),
            args: bytes.into_vec(),
        };
        if call.args.len() + source.len() > MAX_ARGS {
            return answer.give(Err("Rust query arguments exceed 256 KiB".into()));
        }
        let mut guard = self.0.requests.lock().unwrap();
        let Some(queue) = guard.as_mut().filter(|q| q.len() < MAX_QUEUE) else {
            return answer.give(Err("Rust query queue is full or closed".into()));
        };
        queue.push_back(Request { call, answer });
        self.0.wake.notify_one();
    }
}

impl Queue {
    /// The next query, or a wake once none waits: a source that wakes faster than it answers
    /// still gets its answers shown.
    fn next(&self) -> Option<Next> {
        let mut guard = self.requests.lock().unwrap();
        loop {
            if let Some(request) = guard.as_mut()?.pop_front() {
                *self.running.lock().unwrap() = Some(request.call.key);
                return Some(Next::Query(request));
            }
            if self.woken.swap(false, Ordering::AcqRel) {
                return Some(Next::Reread);
            }
            guard = self.wake.wait(guard).unwrap();
        }
    }

    fn waits_for(&self, key: u64) -> bool {
        let open = self.requests.lock().unwrap();
        open.is_some() && *self.running.lock().unwrap() == Some(key)
    }

    fn reread(&self) {
        // The lock keeps the wake from falling between the supervisor's look and its wait.
        let _held = self.requests.lock().unwrap();
        self.woken.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}

struct Generation {
    child: Carrier,
    events: Receiver<Heard>,
}

impl Generation {
    fn start(file: &Path, owner: &Arc<Queue>) -> Result<Self, String> {
        #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
        let probe = owner.probe.clone();
        // The reader thread can outlive the window.
        let waking = Arc::downgrade(owner);
        let (send, events) = mpsc::sync_channel(2);
        let child = Carrier::start_bounded(Command::new(file), MAX_LINE, move |msg| {
            if msg == Heard::Woke {
                if let Some(owner) = waking.upgrade() {
                    owner.reread();
                }
                return;
            }
            #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
            if !matches!(msg, Heard::Answered(_)) {
                if let Some(p) = &probe {
                    p.fail();
                }
            }
            let _ = send.send(msg);
        })?;
        Ok(Self { child, events })
    }

    // The data instance is serial. Only the current request can have
    // reached it. A new child always gets a new reply channel.
    fn answer(
        &mut self,
        call: &Asked,
        host: &mut Needs,
        owner: &Queue,
    ) -> Result<(Result<Vec<u8>, CallFailure>, bool), String> {
        self.child.ask(call)?;
        let mut until = Instant::now() + DEADLINE;
        let mut draining = false;
        loop {
            if owner.requests.lock().unwrap().is_none() {
                return Err("window closed".into());
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("Linux query worker timed out".into());
            }
            match self.events.recv_timeout(left.min(CLOSING)) {
                Ok(Heard::Answered(result)) if result.key == call.key => {
                    let Reply::Called(reply) = result.reply else {
                        return Err("expected a query reply".into());
                    };
                    return Ok((reply, draining));
                }
                Ok(Heard::Answered(_)) => return Err("unexpected Linux query key".into()),
                Ok(Heard::Needs(_, need)) => {
                    let waits = || owner.waits_for(call.key);
                    self.child.give(While(&mut **host, &waits).give(need))?;
                }
                Ok(Heard::Woke) => unreachable!("the reader keeps a wake"),
                Ok(Heard::WriteFailed(_)) => {
                    self.child.interrupt();
                    until = until.min(Instant::now() + DRAIN);
                    draining = true;
                }
                Ok(Heard::Ended(why)) => return Err(why),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Linux query worker stopped".into())
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

fn supervise(file: &Path, mut host: Needs, owner: Arc<Queue>) {
    let mut generation = None::<Generation>;
    let mut starts = VecDeque::new();
    let mut mailbox = Weak::new();
    while let Some(next) = owner.next() {
        let Request { call, answer } = match next {
            Next::Query(request) => request,
            Next::Reread => {
                if let Some(mailbox) = Weak::<Mailbox>::upgrade(&mailbox) {
                    mailbox.put(Mail::Reread);
                }
                continue;
            }
        };
        mailbox = Arc::downgrade(answer.mailbox());
        if generation
            .as_ref()
            .is_some_and(|g| !matches!(g.events.try_recv(), Err(mpsc::TryRecvError::Empty)))
        {
            generation = None;
        }
        if generation.is_none() {
            let now = Instant::now();
            starts.retain(|&start| now.duration_since(start) < Duration::from_secs(10));
            if starts.len() >= 3 {
                answer.give(Err("Linux query worker restarted too often".into()));
                continue;
            }
            starts.push_back(now);
            match Generation::start(file, &owner) {
                Ok(g) => generation = Some(g),
                Err(reason) => {
                    #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
                    if let Some(p) = &owner.probe {
                        p.fail();
                    }
                    answer.give(Err(reason));
                    continue;
                }
            }
        }
        let result = generation
            .as_mut()
            .unwrap()
            .answer(&call, &mut host, &owner);
        #[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
        if let Some(p) = &owner.probe {
            if matches!(result, Ok((Ok(_), false))) {
                p.answered();
            } else {
                p.fail();
            }
        }
        match result {
            Ok((reply, drained)) => {
                answer.complete(reply);
                if drained {
                    generation = None
                }
            }
            Err(why) => {
                answer.give(Err(format!("{}: {why}", call.source)));
                generation = None;
            }
        }
    }
}

#[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
mod health {
    use super::*;
    type Close = futures_channel::mpsc::UnboundedSender<Result<(), String>>;

    #[derive(Default)]
    pub(super) struct State {
        answered: bool,
        ready: Option<futures_channel::oneshot::Sender<()>>,
        drawn: bool,
        failed: bool,
        retired: bool,
        close: Option<Close>,
    }

    #[derive(Clone, Default)]
    pub(crate) struct Probe(pub(super) Arc<Mutex<State>>);

    impl Probe {
        pub(super) fn retire(&self) {
            let mut state = self.0.lock().unwrap();
            state.retired = true;
            state.close.take();
            state.ready.take();
        }
        pub(crate) fn arm(&self, close: Close) {
            let mut state = self.0.lock().unwrap();
            if state.retired {
                return;
            }
            state.close = Some(close);
            if state.failed {
                Self::stop(&mut state)
            }
        }
        fn stop(state: &mut State) {
            if let Some(tx) = state.close.take() {
                let _ =
                    tx.unbounded_send(Err("The Linux query worker failed during startup.".into()));
            }
        }
        pub(super) fn fail(&self) {
            let mut state = self.0.lock().unwrap();
            state.failed = true;
            state.ready.take();
            Self::stop(&mut state);
        }
        fn update(&self, record: impl FnOnce(&mut State)) {
            let mut state = self.0.lock().unwrap();
            if state.failed || state.retired {
                return;
            }
            record(&mut state);
            if state.drawn && state.answered {
                if let Some(ready) = state.ready.take() {
                    let _ = ready.send(());
                }
            }
        }
        pub(super) fn answered(&self) {
            self.update(|state| state.answered = true);
        }
        pub(crate) fn when_ready(&self) -> futures_channel::oneshot::Receiver<()> {
            let (tx, rx) = futures_channel::oneshot::channel();
            self.update(|state| state.ready = Some(tx));
            rx
        }
        pub(crate) fn drawn(&self) {
            self.update(|state| state.drawn = true);
        }
        pub(crate) fn healthy(&self) -> bool {
            let mut state = self.0.lock().unwrap();
            state.close = None;
            !state.failed && !state.retired && state.answered && state.drawn
        }
    }
}
#[cfg(all(feature = "signed-network", feature = "vulkan-canvas"))]
pub(crate) use health::Probe;

#[cfg(all(test, target_os = "linux"))]
#[path = "live_tests.rs"]
mod tests;

#[cfg(all(test, feature = "linked-queries"))]
#[test]
fn linked_queries_skip_cancelled_work_and_discard_a_running_reply() {
    use exact_data_seam::{DataError, DataSource, Value as Data};
    struct Reader(mpsc::Sender<String>, Receiver<()>);
    impl DataSource for Reader {
        fn query(&mut self, name: &str, _: &[Data]) -> Result<Data, DataError> {
            self.0.send(name.to_owned()).unwrap();
            if name == "running" {
                self.1.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            Ok(Data::Number(1.))
        }
    }
    let (ran, names) = mpsc::channel();
    let (finish, wait) = mpsc::channel();
    let mut queries = Queries::linked(move || Reader(ran, wait)).unwrap();
    let mailbox = Arc::new(Mailbox::default());
    let (send, hear) = mpsc::channel();
    mailbox.wake_with(Box::new(move || send.send(()).unwrap()));
    let answer = |key| Answer::to(key, mailbox.clone());
    queries.call("running", &[], answer(1));
    assert_eq!(names.recv_timeout(DEADLINE).unwrap(), "running");
    queries.call("queued", &[], answer(2));
    queries.cancel(1);
    queries.cancel(2);
    queries.call("current", &[], answer(3));
    finish.send(()).unwrap();
    assert_eq!(names.recv_timeout(DEADLINE).unwrap(), "current");
    hear.recv_timeout(DEADLINE).unwrap();
    assert!(matches!(
        mailbox.take(true).as_slice(),
        [Mail::Called(3, Ok(_))]
    ));
}

#[cfg(all(test, feature = "linked-queries"))]
#[test]
fn linked_storage_checks_the_ticket_before_reading_or_keeping() {
    use exact_data_seam::{
        storage, Answer as ResultOf, DataError, DataSource, Outcome, Store, Value as Data,
    };
    use exact_engine_carrier::{Given, Need};
    struct Reader(mpsc::Sender<()>, Receiver<()>);
    impl DataSource for Reader {
        fn grants(&self) -> &str {
            "secret.keep token\nfs.read app:/data"
        }
        fn query(&mut self, name: &str, _: &[Data]) -> Result<Data, DataError> {
            Err(DataError::UnknownSource(name.into()))
        }
        fn answer(&mut self, _: &mut Store, _: &str, _: &[Data]) -> Result<ResultOf, DataError> {
            self.0.send(()).unwrap();
            self.1.recv_timeout(DEADLINE).unwrap();
            Ok(ResultOf::Later(storage::request(
                "fs.readFile",
                &[("path", "app:/data/note.txt")],
            )))
        }
        fn parse(
            &mut self,
            store: &mut Store,
            _: &str,
            _: &[Data],
            outcome: Outcome,
        ) -> Result<ResultOf, DataError> {
            assert_eq!(store.get("token"), Some("sample"));
            assert_eq!(storage::file(outcome)?.as_deref(), Some(&b"note"[..]));
            store.forget("token")?;
            Ok(Data::Bool(true).into())
        }
    }
    struct Host(mpsc::Sender<Need>);
    impl SourceHost for Host {
        fn give(&mut self, need: Need) -> Given {
            self.0.send(need.clone()).unwrap();
            match need {
                Need::Read(_) => Given::Secrets([("token".into(), "sample".into())].into()),
                Need::Storage(_) => Given::Stored(r#"{"base64":"bm90ZQ=="}"#.into()),
                Need::Keep(_) => Given::Kept,
            }
        }
    }
    let (start, started) = mpsc::channel();
    let (finish, wait) = mpsc::channel();
    let (record, needs) = mpsc::channel();
    let mut queries = Queries::linked_with(move || Reader(start, wait), Host(record)).unwrap();
    let mailbox = Arc::new(Mailbox::default());
    let (send, hear) = mpsc::channel();
    mailbox.wake_with(Box::new(move || send.send(()).unwrap()));
    for key in [1, 2] {
        queries.call("note", &[], Answer::to(key, mailbox.clone()));
        started.recv_timeout(DEADLINE).unwrap();
        if key == 1 {
            queries.cancel(key);
        }
        finish.send(()).unwrap();
    }
    hear.recv_timeout(DEADLINE).unwrap();
    assert!(matches!(
        mailbox.take(true).as_slice(),
        [Mail::Called(2, Ok(_))]
    ));
    assert!(matches!(
        needs.try_iter().collect::<Vec<_>>().as_slice(),
        [
            Need::Read(_),
            Need::Read(_),
            Need::Storage(_),
            Need::Keep(_)
        ]
    ));
}
