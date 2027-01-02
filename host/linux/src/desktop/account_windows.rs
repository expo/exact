//! An app whose windows share an account (LLP 1172.009.001 §3). One thread has the door and runs
//! the worker of every window, one turn at a time. The thread that GTK starts for a window passes
//! on what the window hears.
use super::seat::{Door, Seat};
use super::*;
use crate::desktop::windows::{grouped, Group};
use api::account::AuthConfig;
use exact_auth_door::{AccountEngine, Many, Outbound, WindowOpener};
use exact_core_engine::ExactApp;
use exact_store_file_host::NativeDirectory;
use std::collections::BTreeMap;
use std::future::poll_fn;
use std::ops::{Deref, DerefMut};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
use std::task::{Context, Poll, Waker};
use std::thread::JoinHandle;
use std::time::Instant;

/// The account's thread stopped before its windows did.
const UNCLOSED: &str = "The account stopped. Reopen the app to recover it.";

/// What the thread of the account hears.
enum Said {
    Joins(Box<Joined>),
    Hears(u64, Action),
    /// The door has work.
    Wake,
    Refreshed(RefreshTicket, Refreshing),
    /// No window shows the login that ended.
    Left,
    /// Every window has closed.
    End,
}

/// Each window carries this in the frame that empties it. The door answers the sign-out once GTK
/// has dropped them all, so nothing of the old login shows when the next one begins.
pub(in crate::desktop) struct Left(Sender<Said>);

impl Drop for Left {
    fn drop(&mut self) {
        let _ = self.0.send(Said::Left);
    }
}

/// A window that is about to show the account.
struct Joined {
    size: (u32, u32),
    font: text::Font,
    channels: worker::Channels,
    /// Where the thread of the account puts what the window hears.
    events: Sender<Action>,
    answers: Answers,
    authorize: Authorize,
    done: Done,
}

type Outcome = (Result<(), String>, Vec<JoinHandle<()>>);

/// Ends the thread of a window, also if the thread of the account fails.
struct Done {
    tell: Sender<Outcome>,
    input: Sender<Action>,
}

impl Drop for Done {
    fn drop(&mut self) {
        let _ = self.input.send(Action::Wake);
    }
}

/// Pass on what a window hears until its worker has ended, and then wait for its last writes.
fn pass(
    id: u64,
    events: &Receiver<Action>,
    said: &Sender<Said>,
    done: &Receiver<Outcome>,
) -> Result<(), String> {
    loop {
        let ended = match done.try_recv() {
            Err(TryRecvError::Empty) => None,
            ended => Some(ended.map_err(|_| UNCLOSED)?),
        };
        if let Some((result, writes)) = ended {
            for write in writes {
                let _ = write.join();
            }
            return result;
        }
        let action = events.recv().unwrap_or(Action::End);
        let _ = said.send(Said::Hears(id, action));
    }
}

/// What the engine of a window is made with.
struct Place {
    window: Rc<Cell<WindowState>>,
    font: text::Font,
    #[cfg(feature = "event-streams")]
    rows: String,
}

type Places = Rc<RefCell<BTreeMap<u64, Place>>>;

fn opener(places: Places) -> WindowOpener {
    Rc::new(move |id, selection, launched| {
        let places = places.borrow();
        let place = places.get(&id).ok_or("the window has closed")?;
        let mut engine = open_engine(
            id,
            selection,
            launched,
            &place.font,
            place.window.get(),
            #[cfg(feature = "event-streams")]
            &place.rows,
        )?;
        engine.engine_mut().set_rooted(id != 1);
        Ok(engine)
    })
}

/// What waits for an open window.
struct Inbox {
    events: Sender<Action>,
    /// What the door released for it in the turn of another window.
    outbound: Outbound,
    woken: bool,
}

/// What the windows share. The window that runs has it, and the slot has it between the turns.
struct Shared<'a, B: LeasedBackend + 'static> {
    door: Door<'a, B, Many>,
    places: Places,
    inboxes: BTreeMap<u64, Inbox>,
    /// The windows that have something to hear, in the order in which it came. A save in one window
    /// then goes before a later sign-out in another.
    ready: Vec<u64>,
    transport: Arc<ServiceTransport>,
    said: Sender<Said>,
    left: Option<Arc<Left>>,
    #[cfg(test)]
    seed: Seed,
}

type Slot<'a, B> = Rc<Cell<Option<Box<Shared<'a, B>>>>>;

/// A seeded failure.
#[cfg(test)]
#[derive(Clone, Copy, Default, PartialEq)]
enum Seed {
    #[default]
    None,
    /// The end of a login reaches only the window that asked for it.
    TellsOne,
}

impl<B: LeasedBackend + 'static> Shared<'_, B> {
    fn tell(&mut self, id: u64, action: Action) {
        if let Some(inbox) = self.inboxes.get(&id) {
            let _ = inbox.events.send(action);
            if !self.ready.contains(&id) {
                self.ready.push(id);
            }
        }
    }

    fn wake(&mut self, id: u64) {
        let inbox = self.inboxes.get_mut(&id);
        if inbox.is_some_and(|inbox| !std::mem::replace(&mut inbox.woken, true)) {
            self.tell(id, Action::Wake);
        }
    }

    fn wake_all(&mut self) {
        for id in self.inboxes.keys().copied().collect::<Vec<_>>() {
            self.wake(id);
        }
    }

    /// Collect what the door released, and wake each other window that has some of it.
    fn route(&mut self, running: u64) {
        let Outbound {
            sign_in,
            refresh,
            requests,
            calls,
        } = self.door.take_outbound();
        for work in refresh {
            // The answer is for every window, also if this one closes first.
            let (transport, said) = (self.transport.clone(), self.said.clone());
            std::thread::spawn(move || {
                let done = work.refresh_with(&*transport);
                let _ = said.send(Said::Refreshed(work.ticket().clone(), done));
            });
        }
        let asks = self.door.signing_in().unwrap_or(running);
        for step in sign_in {
            if let Some(inbox) = self.inboxes.get_mut(&asks) {
                inbox.outbound.sign_in.push(step);
            }
        }
        for work in requests {
            if let Some(inbox) = self.inboxes.get_mut(&work.capability().window()) {
                inbox.outbound.requests.push(work);
            }
        }
        for call in calls {
            if let Some(inbox) = self.inboxes.get_mut(&call.capability.window()) {
                inbox.outbound.calls.push(call);
            }
        }
        let waits = |outbound: &Outbound| {
            !outbound.sign_in.is_empty()
                || !outbound.requests.is_empty()
                || !outbound.calls.is_empty()
        };
        let others = self.inboxes.iter().filter(|(id, _)| **id != running);
        let others = others.filter(|(_, inbox)| waits(&inbox.outbound));
        for id in others.map(|(id, _)| *id).collect::<Vec<_>>() {
            self.wake(id);
        }
    }

    /// Whether window `id` shows a login that has ended.
    fn ended(&self, id: u64, login: u64) -> bool {
        self.door.leaving() || self.door.generation() != login || self.door.window(id).is_none()
    }
}

/// The place of one window at the door.
struct Beside<'a, B: LeasedBackend + 'static> {
    id: u64,
    /// Present while this window runs.
    held: Option<Box<Shared<'a, B>>>,
    slot: Slot<'a, B>,
    turn: Rc<Turn>,
}

/// What a window and the thread of the account tell each other between its turns.
#[derive(Default)]
struct Turn {
    /// When the window wants to run even if it hears nothing.
    due: Cell<Option<Instant>>,
    /// The writes that were on their way when it closed.
    writes: Cell<Vec<JoinHandle<()>>>,
}

impl<'a, B: LeasedBackend + 'static> Beside<'a, B> {
    fn shared(&self) -> &Shared<'a, B> {
        self.held.as_ref().expect("this window has its turn")
    }

    fn shared_mut(&mut self) -> &mut Shared<'a, B> {
        self.held.as_mut().expect("this window has its turn")
    }
}

impl<'a, B: LeasedBackend + 'static> Deref for Beside<'a, B> {
    type Target = Door<'a, B, Many>;
    fn deref(&self) -> &Self::Target {
        &self.shared().door
    }
}

impl<B: LeasedBackend + 'static> DerefMut for Beside<'_, B> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.shared_mut().door
    }
}

impl<B: LeasedBackend + 'static> Drop for Beside<'_, B> {
    fn drop(&mut self) {
        let Some(mut shared) = self.held.take() else {
            return;
        };
        shared.inboxes.remove(&self.id);
        shared.door.close_window(self.id);
        shared.places.borrow_mut().remove(&self.id);
        self.slot.set(Some(shared));
    }
}

impl<'a, B: LeasedBackend + 'static> Seat<'a, B> for Beside<'a, B> {
    type Shows = Many;

    fn engine(&mut self) -> Option<&mut AccountEngine> {
        let id = self.id;
        self.window_mut(id)
    }

    fn engine_ref(&self) -> Option<&AccountEngine> {
        self.window(self.id)
    }

    fn read_landed(&self) -> bool {
        self.window_read_landed(self.id)
    }

    fn take_outbound(&mut self) -> Outbound {
        let id = self.id;
        let shared = self.shared_mut();
        shared.route(id);
        let inbox = shared.inboxes.get_mut(&id);
        inbox.map_or_else(Outbound::default, |own| std::mem::take(&mut own.outbound))
    }

    async fn next(
        &mut self,
        events: &Receiver<Action>,
        within: Option<Duration>,
        shown: Option<u64>,
    ) -> Result<Action, RecvTimeoutError> {
        let due = within.map(|within| Instant::now() + within);
        self.turn.due.set(due);
        self.slot.set(self.held.take());
        let mut rested = false;
        poll_fn(|_| {
            let shared = self.slot.take().expect("the other windows rest");
            let heard = if shown.is_some_and(|login| shared.ended(self.id, login)) {
                Err(RecvTimeoutError::Timeout)
            } else {
                match events.try_recv() {
                    Ok(action) => Ok(action),
                    Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
                    // A window that is always due leaves a turn to the others.
                    Err(TryRecvError::Empty)
                        if rested && due.is_some_and(|due| due <= Instant::now()) =>
                    {
                        Err(RecvTimeoutError::Timeout)
                    }
                    Err(TryRecvError::Empty) => {
                        rested = true;
                        self.slot.set(Some(shared));
                        return Poll::Pending;
                    }
                }
            };
            self.held = Some(shared);
            Poll::Ready(heard)
        })
        .await
    }

    #[cfg(feature = "event-streams")]
    fn open_stream(
        &mut self,
        generation: u64,
        url: &str,
        headers: Vec<(String, String)>,
        open: impl FnOnce(Vec<(String, String)>),
    ) -> Result<(), exact_auth_door::Unopened> {
        let id = self.id;
        self.open_window_stream(generation, |door| door.window_mut(id), url, headers, open)
    }

    fn end(self, _: &Receiver<Action>, lanes: requests::Lanes) -> Result<(), String> {
        // The thread of the window waits for them, and the other windows go on.
        self.turn.writes.set(lanes.into_writes());
        Ok(())
    }

    fn left(&mut self) -> Option<Arc<Left>> {
        let shared = self.shared_mut();
        let said = &shared.said;
        let left = || Arc::new(Left(said.clone()));
        (shared.door.leaving()).then(|| shared.left.get_or_insert_with(left).clone())
    }
}

/// What opens the account, apart from its windows.
struct Account {
    config: DoorConfig,
    app: Arc<ExactApp>,
    /// How many logins the windows have left.
    logins: Arc<AtomicU64>,
    said: Sender<Said>,
    dev: bool,
    #[cfg(test)]
    seed: Seed,
}

/// The worker of a window.
struct Running<'w> {
    worker: Pin<Box<dyn Future<Output = Result<(), String>> + 'w>>,
    turn: Rc<Turn>,
    done: Done,
}

/// The thread of the account.
struct Host<'a, B: LeasedBackend + 'static> {
    slot: Slot<'a, B>,
    running: BTreeMap<u64, Running<'a>>,
    auth: AuthConfig,
    logins: Arc<AtomicU64>,
    /// The windows empty themselves for the next login.
    leaving: bool,
    wall: WallPoll,
    hours: Option<language::Hours>,
    dev: bool,
    /// The windows that hear nothing under [`Seed::TellsOne`], and the last one that ran.
    #[cfg(test)]
    deaf: Vec<u64>,
    #[cfg(test)]
    last: u64,
}

impl Account {
    /// Open the store when the first window is there, and serve every window until the last one
    /// has closed.
    fn serve<
        const MOTION: bool,
        B: LeasedBackend + 'static,
        S: std::borrow::Borrow<SharedStore<B>>,
        K,
    >(
        self,
        heard: &Receiver<Said>,
        open: impl FnOnce(Sender<Said>) -> Result<(S, K), String>,
    ) -> Result<(), String> {
        let first = match heard.recv() {
            Ok(Said::Joins(window)) => window,
            _ => return Ok(()),
        };
        let (store, _watch) = match open(self.said.clone()) {
            Ok(opened) => opened,
            Err(why) => return refuse(first, heard, why),
        };
        let mut host = match self.host(std::borrow::Borrow::borrow(&store)) {
            Ok(host) => host,
            Err(why) => return refuse(first, heard, why),
        };
        host.join::<MOTION>(first);
        while host.turn::<MOTION>(heard) {}
        host.close(heard)
    }

    fn host<B: LeasedBackend + 'static>(
        self,
        store: &SharedStore<B>,
    ) -> Result<Host<'_, B>, String> {
        let auth = self.config.auth.clone();
        Transport::for_issuer(&auth.issuer)?;
        let (wall, places, said) = (WallPoll::start(wall::read)?, Places::default(), self.said);
        let windows = Many::new(self.app, opener(places.clone()));
        let wakes = said.clone();
        let wake = Arc::new(move || {
            let _ = wakes.send(Said::Wake);
        });
        let directories = Arc::new(|partition| NativeDirectory::new(partition, Default::default()));
        let door = AccountDoor::open_windows(self.config, store, directories, windows, wake)?;
        let shared = Shared {
            door,
            places,
            inboxes: BTreeMap::new(),
            ready: Vec::new(),
            transport: Arc::new(ServiceTransport::new(&auth)),
            said,
            left: None,
            #[cfg(test)]
            seed: self.seed,
        };
        Ok(Host {
            slot: Rc::new(Cell::new(Some(Box::new(shared)))),
            running: BTreeMap::new(),
            auth,
            logins: self.logins,
            leaving: false,
            wall,
            hours: None,
            dev: self.dev,
            #[cfg(test)]
            deaf: Vec::new(),
            #[cfg(test)]
            last: 0,
        })
    }
}

/// Tell every window that opens why it cannot show the account.
fn refuse(first: Box<Joined>, heard: &Receiver<Said>, why: String) -> Result<(), String> {
    let mut next = Some(first);
    loop {
        if let Some(window) = next.take() {
            let _ = window.done.tell.send((Err(why.clone()), Vec::new()));
        }
        match heard.recv() {
            Ok(Said::Joins(window)) => next = Some(window),
            // The window has told the person.
            Ok(Said::End) | Err(_) => return Ok(()),
            Ok(_) => {}
        }
    }
}

impl<'a, B: LeasedBackend + 'static> Host<'a, B> {
    /// Use what the windows share, between their turns.
    fn with<T>(&self, call: impl FnOnce(&mut Shared<'a, B>) -> T) -> T {
        let mut shared = self.slot.take().expect("every window rests");
        let result = call(&mut shared);
        self.slot.set(Some(shared));
        result
    }

    /// As [`Self::with`], for a call that can open an engine.
    fn opening<T>(&self, call: impl FnOnce(&mut Shared<'a, B>) -> T) -> T {
        let launch = language::launch(&self.wall, true, self.hours);
        launching_with(launch, || self.with(call))
    }

    /// Hear what came or wait for it, and give each window that it concerns a turn. False once the
    /// app ends.
    fn turn<const MOTION: bool>(&mut self, heard: &Receiver<Said>) -> bool {
        let (ready, idle) = self.with(|shared| {
            let idle = shared.inboxes.is_empty();
            let due = idle.then(|| shared.door.deadline()).flatten();
            (!shared.ready.is_empty(), due)
        });
        let due = self.running.values().filter_map(|w| w.turn.due.get());
        let due = due.chain(idle).min();
        let mut next = if ready {
            heard.try_recv().ok()
        } else if let Some(due) = due {
            heard
                .recv_timeout(due.saturating_duration_since(Instant::now()))
                .ok()
        } else {
            Some(heard.recv().unwrap_or(Said::End))
        };
        while let Some(said) = next {
            match said {
                Said::End => return false,
                Said::Joins(window) => self.join::<MOTION>(window),
                said => self.hear(said),
            }
            next = heard.try_recv().ok();
        }
        if self.running.is_empty() {
            self.opening(|shared| shared.door.pump());
        }
        self.leave();
        let now = Instant::now();
        let mut turns = self.with(|shared| std::mem::take(&mut shared.ready));
        for (id, window) in &self.running {
            if !turns.contains(id) && window.turn.due.get().is_some_and(|at| at <= now) {
                turns.push(*id);
            }
        }
        for id in turns {
            self.run(id);
            self.leave();
        }
        true
    }

    fn hear(&mut self, said: Said) {
        match said {
            Said::Hears(id, action) => self.with(|shared| shared.tell(id, action)),
            Said::Refreshed(ticket, done) => self.opening(|shared| {
                shared.door.refreshed(&ticket, done);
                shared.wake_all();
            }),
            Said::Left => {
                self.leaving = false;
                self.opening(|shared| {
                    shared.door.views_gone();
                    shared.wake_all();
                });
            }
            _ => self.with(Shared::wake_all),
        }
    }

    /// Run the worker of window `id` until it waits.
    fn run(&mut self, id: u64) {
        self.with(|shared| {
            if let Some(inbox) = shared.inboxes.get_mut(&id) {
                inbox.woken = false;
            }
            shared.ready.retain(|ready| *ready != id);
        });
        #[cfg(test)]
        {
            if self.deaf.contains(&id) {
                return;
            }
            self.last = id;
        }
        let Some(window) = self.running.get_mut(&id) else {
            return;
        };
        let mut context = Context::from_waker(Waker::noop());
        if let Poll::Ready(result) = window.worker.as_mut().poll(&mut context) {
            let window = self.running.remove(&id).expect("the window ran");
            let _ = window.done.tell.send((result, window.turn.writes.take()));
        }
    }

    /// If the login has ended, empty every window before anything else happens.
    fn leave(&mut self) {
        if self.leaving || !self.with(|shared| shared.door.leaving()) {
            return;
        }
        self.leaving = true;
        // No page that this login asked for opens now.
        self.logins.fetch_add(1, Ordering::AcqRel);
        #[cfg(test)]
        if self.with(|s| s.seed == Seed::TellsOne && s.door.phase() == Phase::Inside) {
            self.deaf = self.running.keys().copied().collect();
            self.deaf.retain(|id| *id != self.last);
        }
        let left = self.with(|shared| {
            shared.wake_all();
            let left = || Arc::new(Left(shared.said.clone()));
            shared.left.get_or_insert_with(left).clone()
        });
        for id in self.running.keys().copied().collect::<Vec<_>>() {
            self.run(id);
        }
        self.with(|shared| shared.left = None);
        drop(left);
    }

    /// Open the window `joined`.
    fn join<const MOTION: bool>(&mut self, joined: Box<Joined>) {
        let Joined {
            size,
            font,
            channels,
            events,
            answers,
            authorize,
            done,
        } = *joined;
        let port = channels.port.as_ref().expect("the window has a port");
        let (id, url) = (port.id(), port.opens_at().to_owned());
        self.hours = channels.seen.system.hours;
        let window = Rc::new(Cell::new(WindowState {
            size,
            facts: channels.seen.facts(),
            hours: self.hours,
        }));
        let row = font.row;
        let place = Place {
            window: window.clone(),
            font,
            #[cfg(feature = "event-streams")]
            rows: channels.streams.clone(),
        };
        let transport = self.opening(|shared| {
            shared.places.borrow_mut().insert(id, place);
            let inbox = Inbox {
                events,
                outbound: Outbound::default(),
                woken: false,
            };
            shared.inboxes.insert(id, inbox);
            shared.ready.push(id);
            shared.door.open_window(id, &url);
            shared.transport.clone()
        });
        let turn = Rc::new(Turn::default());
        let (slot, seat) = (self.slot.clone(), turn.clone());
        let (issuer, dev) = (self.auth.issuer.clone(), self.dev);
        let worker = Box::pin(async move {
            let seat = Beside {
                id,
                held: slot.take(),
                slot,
                turn: seat,
            };
            let open = |channels: &mut worker::Channels, answers| {
                let server = (issuer, transport);
                Session::open(
                    |_| Ok(seat),
                    server,
                    authorize,
                    channels,
                    window,
                    dev,
                    answers,
                )
            };
            show::<MOTION, _, _>(open, row, channels, answers).await
        });
        self.running.insert(id, Running { worker, turn, done });
    }

    /// Save what the last windows left.
    fn close(self, heard: &Receiver<Said>) -> Result<(), String> {
        let until = Instant::now() + origin::LIMIT;
        loop {
            let due = self.opening(|shared| {
                let door = &mut shared.door;
                door.pump();
                door.views_gone();
                let open = matches!(
                    door.phase(),
                    Phase::Inside | Phase::Starting | Phase::Closing
                );
                open.then(|| door.deadline().unwrap_or(until).min(until))
            });
            let Some(due) = due else {
                break;
            };
            if Instant::now() >= until {
                return Err("Closing timed out. Reopen the app and check your changes.".into());
            }
            let _ = heard.recv_timeout(due.saturating_duration_since(Instant::now()));
        }
        self.with(|shared| match shared.door.ended() {
            Some(e) => origin::closed(e.unsaved, e.unconfirmed, e.store_close.is_some()),
            None => Ok(()),
        })
    }
}

/// Open the windows of `app`, which has an account. `answers` completes the setup of each.
pub(super) fn present<const MOTION: bool>(
    app: &api::App,
    plan: &exact_plan::Plan,
    entry: LaunchUrl,
    config: DoorConfig,
    open: impl FnOnce() -> Result<SharedStore<exact_secrets::LinuxStore>, String> + Send + 'static,
    browser: Browser,
    dev: bool,
    answers: impl Fn(&mut Options) -> Result<Answers, String>,
) -> Result<(), String> {
    let (account, heard) = Account::new(config, plan, dev);
    let open = move |said: Sender<Said>| {
        let store = open()?;
        let watch = store.backend().watch(move || {
            let _ = said.send(Said::Wake);
        });
        let watch = watch.map_err(|e| e.to_string())?;
        Ok((store, watch))
    };
    account.run::<MOTION, _, _, _>(heard, app, plan, entry, open, |options, window| {
        // A second launch brings the first window forward, and the browser the one that asked.
        if browser.window.upgrade().is_none() {
            browser.window.set(Some(window));
        }
        // It ends with the last thread that can still ask.
        let (send, notices) = unbounded();
        drop(browser::listen(
            Rc::new(window.downgrade()),
            browser.window.clone(),
            notices,
        ));
        Ok((answers(options)?, browser.authorize(&app.name, send)))
    })
}

impl Account {
    fn new(config: DoorConfig, plan: &exact_plan::Plan, dev: bool) -> (Self, Receiver<Said>) {
        let (said, heard) = mpsc::channel();
        let account = Self {
            config,
            app: ExactApp::new(plan.clone()),
            logins: Arc::default(),
            said,
            dev,
            #[cfg(test)]
            seed: Seed::None,
        };
        (account, heard)
    }

    /// Show the windows, and return once the account has closed after the last one.
    fn run<
        const MOTION: bool,
        B: LeasedBackend + 'static,
        S: std::borrow::Borrow<SharedStore<B>>,
        K,
    >(
        self,
        heard: Receiver<Said>,
        app: &api::App,
        plan: &exact_plan::Plan,
        entry: LaunchUrl,
        open: impl FnOnce(Sender<Said>) -> Result<(S, K), String> + Send + 'static,
        setup: impl Fn(&mut Options, &Window) -> Result<(Answers, Authorize), String>,
    ) -> Result<(), String> {
        let (said, dev) = (self.said.clone(), self.dev);
        let group = Group::of_account(self.app.clone(), self.logins.clone());
        let turns = exact_core_plan::plan_reads_orientation(plan);
        let account = thread::spawn(move || self.serve::<MOTION, B, S, K>(&heard, open));
        let ran = grouped::<MOTION, _>(app, plan, entry, dev, Some(group), |options, id, _, _| {
            options.drain_on_close = true;
            #[cfg(feature = "custom-sidebar")]
            {
                options.custom_sidebar = false;
            }
            let window = options.member.as_ref().map(|member| member.window.clone());
            let window = window.expect("a grouped window is a member");
            let target = Rc::<glib::WeakRef<Window>>::default();
            options.collection = Some(opening::Collection::Account(target));
            let ready = setup(options, &window);
            let said = said.clone();
            move |font, channels: worker::Channels| {
                let (answers, authorize) = ready?;
                join(id, font, channels, turns, answers, authorize, &said)
            }
        });
        let _ = said.send(Said::End);
        ran.and(account.join().map_err(|_| UNCLOSED)?)
    }
}

/// Show window `id` until it closes, on the thread that GTK started for it.
fn join(
    id: u64,
    font: text::Font,
    mut channels: worker::Channels,
    turns: bool,
    answers: Answers,
    authorize: Authorize,
    said: &Sender<Said>,
) -> Result<(), String> {
    let (events, heard) = mpsc::channel();
    let seen = &mut channels.seen;
    let size = origin::first_size(&channels.events, |action| match action {
        // Another window can send this one to a page before it shows any.
        Action::Open(login, url) => {
            let _ = events.send(Action::Open(*login, url.clone()));
        }
        action => seen.hear(action),
    })?;
    let Some(size) = size else {
        return Ok(());
    };
    if let Some(door) = channels.turns.take().filter(|_| turns) {
        channels.seen.turn = door.follow();
    }
    let heard = std::mem::replace(&mut channels.events, heard);
    let (tell, done) = mpsc::channel();
    let input = channels.input.clone();
    let joined = Joined {
        size,
        font,
        channels,
        events,
        answers,
        authorize,
        done: Done { tell, input },
    };
    said.send(Said::Joins(Box::new(joined)))
        .map_err(|_| UNCLOSED)?;
    pass(id, &heard, said, &done)
}

#[cfg(test)]
#[path = "account_windows_tests.rs"]
mod tests;
