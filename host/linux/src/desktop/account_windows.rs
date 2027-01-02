//! An app whose windows share an account (LLP 1172.009.001 §3). One thread has the door and runs
//! the worker of every window, one turn at a time. What the windows hear comes to it in one queue.
use super::seat::{Door, Seat};
use super::*;
use crate::desktop::windows::{self, grouped, Group};
use crate::returns::Returns;
use api::account::AuthConfig;
use exact_auth_door::{AccountEngine, Many, Outbound, WindowOpener};
use exact_auth_oauth::AccountState;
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
    /// A window opens. This comes before all that it hears.
    Opens(u64),
    Joins(Box<Joined>),
    Hears(u64, Action),
    /// The door has work.
    Wake,
    Refreshed(RefreshTicket, Refreshing),
    /// A request has its answer, which its window has heard or has closed before. True is a write.
    Landed(DoorCapability, bool),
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
    font: text::Font,
    channels: worker::Channels,
    answers: Answers,
    authorize: Authorize,
    done: Sender<Outcome>,
}

impl Joined {
    fn id(&self) -> u64 {
        let port = self.channels.port.as_ref();
        port.expect("the window has a port").id()
    }
}

/// How a window ended, and the writes that were on their way.
type Outcome = (Result<(), String>, Vec<JoinHandle<()>>);

/// A window that can show the account at `size`, and what it heard after that.
struct Ready {
    joined: Box<Joined>,
    size: (u32, u32),
    later: Vec<Action>,
}

/// The windows that do not show the account yet, with what each of them heard.
#[derive(Default)]
struct Lobby(BTreeMap<u64, (Vec<Action>, Option<Box<Joined>>)>);

impl Lobby {
    /// Returns the window that can open now, or `said` if it is about no window in here.
    fn hear(&mut self, said: Said) -> Result<Option<Ready>, Said> {
        let id = match said {
            Said::Opens(id) => {
                self.0.insert(id, Default::default());
                return Ok(None);
            }
            Said::Joins(joined) => {
                let id = joined.id();
                self.0.entry(id).or_default().1 = Some(joined);
                id
            }
            Said::Hears(id, action) => match self.0.get_mut(&id) {
                Some((heard, _)) => {
                    heard.push(action);
                    id
                }
                None => return Err(Said::Hears(id, action)),
            },
            said => return Err(said),
        };
        Ok(self.ready(id))
    }

    /// Window `id`, once it has joined and has a size. One that closes before leaves.
    fn ready(&mut self, id: u64) -> Option<Ready> {
        let (heard, joined) = self.0.get_mut(&id)?;
        joined.as_ref()?;
        let sized = |action: &Action| matches!(action, Action::Size(..) | Action::End);
        let at = heard.iter().position(sized)?;
        let (mut heard, joined) = self.0.remove(&id)?;
        let (mut joined, later) = (joined?, heard.split_off(at + 1));
        let size = match heard.pop()? {
            Action::Size(w, h) => worker::dimensions(w, h).map(Some),
            _ => Ok(None),
        };
        let size = match size {
            Ok(Some(size)) => size,
            ended => {
                let _ = joined.done.send((ended.map(drop), Vec::new()));
                return None;
            }
        };
        // Another window can send this one to a page before it shows any.
        let (opens, heard): (Vec<_>, Vec<_>) =
            (heard.into_iter()).partition(|action| matches!(action, Action::Open(..)));
        (heard.iter()).for_each(|action| joined.channels.seen.hear(action));
        let later = opens.into_iter().chain(later).collect();
        Some(Ready {
            joined,
            size,
            later,
        })
    }
}

/// What the engine of a window is made with.
struct Place {
    rooted: bool,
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
        engine.engine_mut().set_rooted(place.rooted);
        Ok(engine)
    })
}

/// What waits for an open window.
struct Inbox {
    /// Where its worker takes the input of its turn.
    events: Sender<Action>,
    /// What the door released for it in the turn of another window.
    outbound: Outbound,
}

/// What the windows share. The window that runs has it, and the slot has it between the turns.
struct Shared<'a, B: LeasedBackend + 'static> {
    door: Door<'a, B, Many>,
    places: Places,
    inboxes: BTreeMap<u64, Inbox>,
    /// The windows that the door has something for.
    woken: Vec<u64>,
    lanes: requests::Lanes,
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
    fn wake(&mut self, id: u64) {
        if self.inboxes.contains_key(&id) && !self.woken.contains(&id) {
            self.woken.push(id);
        }
    }

    fn wake_all(&mut self) {
        for id in self.inboxes.keys().copied().collect::<Vec<_>>() {
            self.wake(id);
        }
    }

    /// A lane can have room now. Any window sends what waits there.
    fn send_on(&mut self) {
        if self.lanes.waits() {
            self.wake_all();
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
        // The engine that a partition starts with is made for the oldest window, also if that one
        // closes first.
        if shared.door.phase() != Phase::Starting {
            let (places, inboxes) = (&shared.places, &shared.inboxes);
            places.borrow_mut().retain(|id, _| inboxes.contains_key(id));
        }
        shared.send_on();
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

    fn engine_of(&self, window: u64) -> Option<&AccountEngine> {
        self.window(window)
    }

    fn lanes(&mut self) -> &mut requests::Lanes {
        &mut self.shared_mut().lanes
    }

    fn when_landed(
        &self,
        capability: &DoorCapability,
        wrote: bool,
    ) -> impl FnOnce() + Send + 'static {
        let (said, capability) = (self.shared().said.clone(), capability.clone());
        move || {
            let _ = said.send(Said::Landed(capability, wrote));
        }
    }

    /// The account hears [`Said::Landed`], also once this window has closed.
    fn landed(&mut self, _: &DoorCapability, _: bool) {}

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

    fn end(mut self, _: &Receiver<Action>) -> Result<(), String> {
        // The thread of the window waits for them, and the other windows go on.
        let id = self.id;
        let writes = self.lanes().take_writes(id);
        self.turn.writes.set(writes);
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
    /// What the windows come back with.
    returns: Option<Arc<Returns>>,
    said: Sender<Said>,
    dev: bool,
    #[cfg(test)]
    seed: Seed,
    /// Runs on the thread of a partition before it opens.
    #[cfg(test)]
    opens: Arc<dyn Fn() + Send + Sync>,
}

/// The worker of a window.
struct Running<'w> {
    worker: Pin<Box<dyn Future<Output = Result<(), String>> + 'w>>,
    turn: Rc<Turn>,
    done: Sender<Outcome>,
}

/// The thread of the account.
struct Host<'a, B: LeasedBackend + 'static> {
    slot: Slot<'a, B>,
    lobby: Lobby,
    running: BTreeMap<u64, Running<'a>>,
    auth: AuthConfig,
    logins: Arc<AtomicU64>,
    returns: Option<Arc<Returns>>,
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
        let mut lobby = Lobby::default();
        let first = loop {
            match heard.recv() {
                Ok(Said::End) | Err(_) => return Ok(()),
                Ok(said) => {
                    if let Ok(Some(first)) = lobby.hear(said) {
                        break first;
                    }
                }
            }
        };
        let (store, _watch) = match open(self.said.clone()) {
            Ok(opened) => opened,
            Err(why) => return refuse(first, lobby, heard, why),
        };
        let mut host = match self.host(std::borrow::Borrow::borrow(&store)) {
            Ok(host) => host,
            Err(why) => return refuse(first, lobby, heard, why),
        };
        host.lobby = lobby;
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
        #[cfg(test)]
        let opens = self.opens;
        let directories = Arc::new(move |partition| {
            #[cfg(test)]
            opens();
            NativeDirectory::new(partition, Default::default())
        });
        let settings = settings::of_accounts(self.config.base.clone());
        let mut door = AccountDoor::open_windows(self.config, store, directories, windows, wake)?;
        door.set_account_settings(settings);
        let shared = Shared {
            door,
            places,
            inboxes: BTreeMap::new(),
            woken: Vec::new(),
            lanes: Default::default(),
            transport: Arc::new(ServiceTransport::new(&auth)),
            said,
            left: None,
            #[cfg(test)]
            seed: self.seed,
        };
        Ok(Host {
            slot: Rc::new(Cell::new(Some(Box::new(shared)))),
            lobby: Lobby::default(),
            running: BTreeMap::new(),
            auth,
            logins: self.logins,
            returns: self.returns,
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
fn refuse(
    first: Ready,
    mut lobby: Lobby,
    heard: &Receiver<Said>,
    why: String,
) -> Result<(), String> {
    let mut next = Some(first);
    loop {
        if let Some(window) = next {
            let _ = window.joined.done.send((Err(why.clone()), Vec::new()));
        }
        next = match heard.recv() {
            // The window has told the person.
            Ok(Said::End) | Err(_) => return Ok(()),
            Ok(said) => lobby.hear(said).unwrap_or_default(),
        };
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

    /// Hear what came next or wait for it, and then give a turn to each window that the door has
    /// something for or that is due. False once the app ends.
    fn turn<const MOTION: bool>(&mut self, heard: &Receiver<Said>) -> bool {
        let (woken, idle) = self.with(|shared| {
            let idle = shared.inboxes.is_empty();
            let due = idle.then(|| shared.door.deadline()).flatten();
            (!shared.woken.is_empty(), due)
        });
        let due = self.running.values().filter_map(|w| w.turn.due.get());
        let due = due.chain(idle).min();
        let next = if woken {
            heard.try_recv().ok()
        } else if let Some(due) = due {
            heard
                .recv_timeout(due.saturating_duration_since(Instant::now()))
                .ok()
        } else {
            Some(heard.recv().unwrap_or(Said::End))
        };
        if let Some(said) = next {
            match self.lobby.hear(said) {
                Ok(None) => {}
                Ok(Some(window)) => self.join::<MOTION>(window),
                Err(Said::End) => return false,
                Err(Said::Hears(id, action)) => self.run(id, Some(action)),
                Err(said) => self.hear(said),
            }
        }
        if self.running.is_empty() {
            self.opening(|shared| shared.door.pump());
        }
        self.leave();
        let now = Instant::now();
        let woken = self.with(|shared| std::mem::take(&mut shared.woken));
        let is_due = |window: &Running| window.turn.due.get().is_some_and(|at| at <= now);
        let due = self.running.iter().filter(|(_, window)| is_due(window));
        let due = due.map(|(id, _)| *id).filter(|id| !woken.contains(id));
        let due = due.map(|id| (id, None)).collect::<Vec<_>>();
        let woken = woken.into_iter().map(|id| (id, Some(Action::Wake)));
        for (id, action) in woken.chain(due) {
            self.run(id, action);
            self.leave();
        }
        true
    }

    fn hear(&mut self, said: Said) {
        match said {
            Said::Refreshed(ticket, done) => self.opening(|shared| {
                shared.door.refreshed(&ticket, done);
                shared.wake_all();
            }),
            Said::Landed(capability, wrote) => self.with(|shared| {
                shared.lanes.landed(&capability, wrote);
                shared.send_on();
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

    /// Give `action` to the worker of window `id`, and run it until it waits.
    fn run(&mut self, id: u64, action: Option<Action>) {
        self.with(|shared| {
            if let (Some(inbox), Some(action)) = (shared.inboxes.get(&id), action) {
                let _ = inbox.events.send(action);
            }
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
            let _ = window.done.send((result, window.turn.writes.take()));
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
            self.run(id, None);
        }
        // The sign-out is not answered before this, and a window that has closed saves nothing now.
        let ended = self.with(|shared| match shared.door.snapshot().state {
            AccountState::SignedOut => true,
            AccountState::SignedIn => shared.door.partition().is_some(),
            // The same login can come back.
            AccountState::Locked | AccountState::Unavailable => false,
        });
        if let Some(returns) = self.returns.as_ref().filter(|_| ended) {
            returns.end_login();
        }
        self.with(|shared| shared.left = None);
        drop(left);
    }

    /// Open a window.
    fn join<const MOTION: bool>(&mut self, window: Ready) {
        let Ready {
            joined,
            size,
            later,
        } = window;
        let Joined {
            font,
            mut channels,
            answers,
            authorize,
            done,
        } = *joined;
        let (events, heard) = mpsc::channel();
        channels.events = heard;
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
            rooted: port.rooted(),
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
            };
            shared.inboxes.insert(id, inbox);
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
        self.run(id, None);
        for action in later {
            self.leave();
            self.run(id, Some(action));
        }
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

/// A second launch brings forward `front`, which is another window once that one closes.
fn keep_front(window: &Window, front: &Rc<glib::WeakRef<Window>>) {
    if front.upgrade().is_none() {
        front.set(Some(window));
    }
    let front = front.clone();
    window.connect_unmap(move |gone| {
        if front.upgrade().as_ref() != Some(gone) {
            return;
        }
        let windows = Window::list_toplevels().into_iter();
        let others = windows
            .filter_map(|other| other.downcast::<Window>().ok())
            .filter(|other| other != gone && other.transient_for().is_none());
        // A status item can keep a window that is hidden.
        if let Some(other) = others.max_by_key(WidgetExt::is_visible) {
            front.set(Some(&other));
        }
    });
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
        // The browser brings forward the window that asked.
        keep_front(window, &browser.window);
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
        let folder = || Ok(config.base.clone());
        let returns = (!dev).then(|| Returns::open(plan, folder)).flatten();
        let account = Self {
            returns,
            config,
            app: ExactApp::new(plan.clone()),
            logins: Arc::default(),
            said,
            dev,
            #[cfg(test)]
            seed: Seed::None,
            #[cfg(test)]
            opens: Arc::new(|| {}),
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
        let queue = said.clone();
        let shared = windows::Account {
            logins: self.logins.clone(),
            hears: Arc::new(move |id, action| {
                let _ = queue.send(Said::Hears(id, action));
            }),
            returns: self.returns.clone(),
        };
        let group = Group::of_account(self.app.clone(), shared);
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
            let _ = said.send(Said::Opens(id));
            let said = said.clone();
            move |font, mut channels: worker::Channels| {
                let (answers, authorize) = ready?;
                if let Some(door) = channels.turns.take().filter(|_| turns) {
                    channels.seen.turn = door.follow();
                }
                show_until_closed(font, channels, answers, authorize, &said)
            }
        });
        let _ = said.send(Said::End);
        ran.and(account.join().map_err(|_| UNCLOSED)?)
    }
}

/// Show a window until it closes, on the thread that GTK started for it.
fn show_until_closed(
    font: text::Font,
    channels: worker::Channels,
    answers: Answers,
    authorize: Authorize,
    said: &Sender<Said>,
) -> Result<(), String> {
    let (done, ended) = mpsc::channel();
    let joined = Joined {
        font,
        channels,
        answers,
        authorize,
        done,
    };
    said.send(Said::Joins(Box::new(joined)))
        .map_err(|_| UNCLOSED)?;
    let (result, writes) = ended.recv().map_err(|_| UNCLOSED)?;
    for write in writes {
        let _ = write.join();
    }
    result
}

#[cfg(test)]
#[path = "account_windows_tests.rs"]
mod tests;
