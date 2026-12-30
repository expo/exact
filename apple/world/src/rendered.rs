//! Real GPU-rendered Apple world adapter over `exact-game-hosted::HostedWorld`
//! (LLP 1221.000 D4.2, LLP 1187.000).
//!
//! Bridges `exact-game-hosted::HostedWorld` (`exact-game-session` +
//! `exact-game-render-core` + baked Metal shader bundles) onto `apple/world`'s
//! `AppleDeviceEvent`, `Sides` (anchors, haptics, wake), and optional
//! `WorldSurface` record projection without duplicating rendering or session
//! logic.
#![forbid(unsafe_code)]

use crate::{
    AppleDeviceEvent, Sides, WorldAnchor, WorldSurface, MAX_ANCHORS, MAX_PENDING_HAPTICS,
    MAX_RECORD_BYTES,
};
use exact_game_core::Player;
use exact_game_host::{
    Event, Failed, Format, Frame, FrameAnswer, FrameClock, Input, Level, Made, RecordAnswer,
    Refusal, RegisterBundle, Reply, ViewFacts, WallTime, World,
};
use exact_game_hosted::{DeviceEvent, HostedWorld as GameHostedWorld, VIEW};
use exact_game_session::{At, GamepadAxis, GamepadButton, Pad};
use std::sync::atomic::Ordering;

/// An [`exact_game_hosted::HostedWorld`] adapted to [`AppleDeviceEvent`] and
/// Apple [`Sides`] side channels (anchors, haptics, and optional custom JSON
/// surface records).
pub struct RenderedWorld {
    inner: GameHostedWorld,
    sides: Sides,
    surface: Option<Box<dyn WorldSurface>>,
    view_points: [f64; 2],
    last_anchors: Vec<WorldAnchor>,
    pending_record: Option<String>,
    pending_record_error: Option<Refusal>,
    record_seq: u64,
}

#[cfg(feature = "models")]
impl Sides {
    /// Publish the session's reserved places to this Apple mount before wrapping the world.
    pub fn install_models(
        &self,
        world: &mut GameHostedWorld,
        uploads: exact_game_session::Uploads,
    ) -> Result<(), Refusal> {
        let models = world.models(uploads, self.draw.clone())?;
        self.status
            .models
            .set(Box::new(models))
            .map_err(|_| Refusal("install model places once per mount".into()))
    }
}

#[cfg(feature = "models")]
impl crate::WorldSession {
    /// A worker handle for this mount. Closing the world disconnects outstanding replies.
    pub fn models(&self) -> Option<exact_game_hosted::Models> {
        if !self.ready() || self.ended() {
            return None;
        }
        self.status.models.get().map(|models| (**models).clone())
    }
}

impl RenderedWorld {
    /// Wrap a real rendered [`exact_game_hosted::HostedWorld`] and return a
    /// [`Made<AppleDeviceEvent>`] ready for `apple/world`'s frame thread.
    pub fn from_hosted(
        hosted: GameHostedWorld,
        sides: Sides,
        kept: Option<&[u8]>,
        at: WallTime,
    ) -> Result<Made<AppleDeviceEvent>, Refusal> {
        Self::build(hosted, None, sides, kept, at)
    }

    /// Wrap a real rendered [`exact_game_hosted::HostedWorld`] together with a
    /// [`WorldSurface`] supplying Contract HUD JSON records, projected
    /// [`WorldAnchor`]s, and synchronized haptics.
    pub fn from_hosted_with_surface<S: WorldSurface>(
        hosted: GameHostedWorld,
        surface: S,
        sides: Sides,
        kept: Option<&[u8]>,
        at: WallTime,
    ) -> Result<Made<AppleDeviceEvent>, Refusal> {
        Self::build(hosted, Some(Box::new(surface)), sides, kept, at)
    }

    /// Read-only access to the wrapped [`exact_game_hosted::HostedWorld`].
    pub fn inner(&self) -> &GameHostedWorld {
        &self.inner
    }

    fn listen_for_shake(hosted: &mut GameHostedWorld, sides: &Sides) {
        let status = sides.status.clone();
        let wake = sides.wake.clone();
        hosted.set_shake(move |wanted| {
            let previous = status.shake_generation.fetch_add(1, Ordering::SeqCst);
            debug_assert_eq!(wanted, previous % 2 == 0);
            if status.ready.load(Ordering::SeqCst) {
                wake();
            }
        });
    }

    fn build(
        hosted: GameHostedWorld,
        surface: Option<Box<dyn WorldSurface>>,
        sides: Sides,
        kept: Option<&[u8]>,
        at: WallTime,
    ) -> Result<Made<AppleDeviceEvent>, Refusal> {
        let mut hosted = hosted;
        if cfg!(target_os = "ios") {
            Self::listen_for_shake(&mut hosted, &sides);
        }
        hosted.into_made_with(kept, at, move |inner| {
            if inner
                .session()
                .device_bindings()
                .is_some_and(|bindings| bindings.wants_gamepad(Player(0)))
            {
                sides.status.wants_gamepad.store(true, Ordering::SeqCst);
            }
            if let Some(audio) = inner.audio_output() {
                *sides.audio.lock().unwrap_or_else(|e| e.into_inner()) = Some(audio);
                (sides.wake)();
            }
            let mut sides = sides;
            if let Some(turns) = &mut sides.turns {
                turns.changed(inner.session().sim().expect("mounted simulation"));
            }
            let mut rendered = Self {
                inner,
                sides,
                surface,
                view_points: [0.0, 0.0],
                last_anchors: Vec::new(),
                pending_record: None,
                pending_record_error: None,
                record_seq: 0,
            };
            rendered.refresh_surface();
            rendered
        })
    }

    fn refresh_surface(&mut self) {
        let mut woke = false;
        let hosted_haptics = self.inner.take_haptics();
        if !hosted_haptics.is_empty() {
            let mut q = self.sides.haptics.lock().unwrap_or_else(|e| e.into_inner());
            for cue in hosted_haptics {
                if q.len() < MAX_PENDING_HAPTICS {
                    q.push(cue);
                }
            }
            woke = true;
        }
        let Some(surface) = self.surface.as_mut() else {
            if woke {
                (self.sides.wake)();
            }
            return;
        };
        let Some(sim) = self.inner.session().sim() else {
            if woke {
                (self.sides.wake)();
            }
            return;
        };

        if let Some(json) = surface.record(sim) {
            if json.len() <= MAX_RECORD_BYTES {
                self.pending_record = Some(json);
                self.pending_record_error = None;
                woke = true;
            } else {
                self.pending_record = None;
                self.pending_record_error = Some(Refusal(format!(
                    "surface record exceeds {MAX_RECORD_BYTES} bytes ({})",
                    json.len()
                )));
                woke = true;
            }
        }

        let mut anchors = surface.anchors(sim, self.view_points);
        if anchors.len() > MAX_ANCHORS {
            anchors.truncate(MAX_ANCHORS);
        }
        if anchors != self.last_anchors {
            self.last_anchors = anchors.clone();
            *self.sides.anchors.lock().unwrap_or_else(|e| e.into_inner()) = Some(anchors);
        }

        let haptics = surface.take_haptics(sim);
        if !haptics.is_empty() {
            let mut q = self.sides.haptics.lock().unwrap_or_else(|e| e.into_inner());
            for cue in haptics {
                if q.len() < MAX_PENDING_HAPTICS {
                    q.push(cue);
                }
            }
            woke = true;
        }

        if woke {
            (self.sides.wake)();
        }
    }
}

impl World<AppleDeviceEvent> for RenderedWorld {
    fn shaders(
        &mut self,
        format: Format,
        generation: u32,
        register: &mut RegisterBundle<'_>,
    ) -> Result<(), Refusal> {
        self.inner.shaders(format, generation, register)
    }

    fn view(&mut self, facts: ViewFacts) -> Result<[u32; 2], Refusal> {
        self.view_points = [f64::from(facts.points[0]), f64::from(facts.points[1])];
        self.inner.view(facts)
    }

    fn admit(&mut self, input: Input<'_, AppleDeviceEvent>) -> Result<(), Refusal> {
        match input {
            Input::Device { at, event } => {
                let mapped = match event {
                    AppleDeviceEvent::Pointer { phase, at: pos } => DeviceEvent::Pointer(At {
                        view: VIEW,
                        at: pos,
                        origin: [0.0; 2],
                        ratio: 1.0,
                        phase,
                    }),
                    #[cfg(exact_game_two_contacts)]
                    AppleDeviceEvent::Contact { slot, phase, at } => DeviceEvent::Contact(
                        slot,
                        At {
                            view: VIEW,
                            at,
                            origin: [0.0; 2],
                            ratio: 1.0,
                            phase,
                        },
                    ),
                    AppleDeviceEvent::Shake(generation) => {
                        if generation != self.sides.status.shake_generation.load(Ordering::SeqCst) {
                            return Ok(());
                        }
                        DeviceEvent::Shake
                    }
                    AppleDeviceEvent::PadLeft { pad } => DeviceEvent::Pad(pad, Pad::Left),
                    AppleDeviceEvent::Action { name, down } => DeviceEvent::Key(name, down),
                    AppleDeviceEvent::PadButton { pad, button, down } => {
                        let button = GamepadButton::ALL
                            .get(usize::from(button))
                            .ok_or_else(|| Refusal("supply a standard gamepad button".into()))?;
                        DeviceEvent::Pad(pad, Pad::Button(*button, down))
                    }
                    AppleDeviceEvent::PadAxis { pad, axis, value } => {
                        let axis = GamepadAxis::ALL
                            .get(usize::from(axis))
                            .ok_or_else(|| Refusal("supply a standard gamepad axis".into()))?;
                        DeviceEvent::Pad(pad, Pad::standard_axis(*axis, value))
                    }
                    AppleDeviceEvent::Step(_) => return Ok(()),
                    #[cfg(feature = "surface")]
                    AppleDeviceEvent::Surface(_) => return Ok(()),
                };
                self.inner.admit(Input::Device { at, event: mapped })
            }
            Input::Post { at, text } => self.inner.admit(Input::Post { at, text }),
            Input::Focus { at, focused } => self.inner.admit(Input::Focus { at, focused }),
        }
    }

    fn frame(&mut self, clock: FrameClock, out: &mut Frame) -> Result<FrameAnswer, Failed> {
        let answer = self.inner.frame(clock, out)?;
        if let Some(turns) = &mut self.sides.turns {
            if self
                .inner
                .session()
                .sim()
                .is_some_and(|sim| turns.changed(sim))
            {
                turns
                    .status
                    .foreground(self.inner.capture(turns.clocks.wall()), &self.sides.wake);
            }
        }
        self.refresh_surface();
        Ok(answer)
    }

    fn record(&mut self, out: &mut String) -> Result<RecordAnswer, Refusal> {
        if self.surface.is_some() {
            if let Some(err) = self.pending_record_error.take() {
                return Err(err);
            }
            let Some(json) = self.pending_record.take() else {
                return Ok(RecordAnswer::default());
            };
            self.record_seq = self.record_seq.saturating_add(1);
            out.clear();
            out.push_str(&json);
            return Ok(RecordAnswer {
                sequence: Some(self.record_seq),
                refused: Vec::new(),
            });
        }
        self.inner.record(out)
    }

    fn state(&mut self, event: Event, at: WallTime) -> Result<(), Refusal> {
        self.inner.state(event, at)
    }

    fn pressure(&mut self, memory: Level, thermal: Level) {
        self.inner.pressure(memory, thermal);
    }

    fn replies(&mut self, replies: &[Reply]) {
        self.inner.replies(replies);
    }

    fn save(&mut self, at: WallTime) -> Result<Vec<u8>, Refusal> {
        self.inner.save(at)
    }
}

#[test]
fn a_silent_world_wakes_for_shake_and_drops_input_from_a_previous_binding() {
    use exact_game_core::{Camera, Game, Identity, Lens, Registration, ViewTick};
    use exact_game_host::HostTime;
    use exact_game_session::{Bindings, Origin, Session};
    use std::sync::{mpsc, Arc};

    struct Quiet;
    impl Game for Quiet {
        type Args = ();
        fn registration() -> Registration {
            Registration::new()
        }
        fn setup(_: &mut exact_game_core::World, _: &()) {}
        fn tick(_: &mut exact_game_core::World, _: &exact_game_core::Input, _: &()) {}
        fn view(_: &exact_game_core::Read, view: &mut ViewTick) {
            view.camera(Camera::new(
                exact_game_core::math::Pose::IDENTITY,
                Lens::orthographic(4.),
            ));
        }
    }

    let mut session = Session::new(0, 0);
    session
        .make(|| Ok(Origin::of::<Quiet>(Identity::default(), vec![], 1, |_| {})))
        .unwrap();
    let mut bindings = Bindings::new();
    bindings.bind_action(Player(0), "roll", "Shake").unwrap();
    session.devices(bindings.clone()).unwrap();
    let mut changes = [Bindings::new(), bindings].into_iter();
    let mut hosted = GameHostedWorld::new(session, None)
        .unwrap()
        .with_record(|_| None);
    // This hook can change bindings between frames without another input.
    hosted.set_sound_sink(move |session| {
        if let Some(next) = changes.next() {
            session.rebind(next).unwrap();
        }
    });
    let (tx, rx) = mpsc::channel();
    let sides = Sides::new(Arc::new(move || tx.send(()).unwrap()));
    RenderedWorld::listen_for_shake(&mut hosted, &sides);
    let made = RenderedWorld::from_hosted(hosted, sides.clone(), None, WallTime(0)).unwrap();
    let Made::Ready { mut world, .. } = made else {
        panic!("fresh world")
    };
    world
        .shaders(Format::Rgba8Unorm, 0, &mut |_| Ok(()))
        .unwrap();
    world.view(crate::view_facts([64; 2], 1.)).unwrap();
    assert!(rx.try_recv().is_err());
    sides.status.mark_ready(&*sides.wake);
    let generation = || sides.status.shake_generation.load(Ordering::SeqCst);
    assert_eq!(rx.try_recv(), Ok(()), "ready wake");
    let queued = AppleDeviceEvent::Shake(generation());
    assert_eq!(generation(), 1);
    let mut now = 0;
    let mut advance = |world: &mut dyn World<AppleDeviceEvent>| {
        let period = 16_666_667;
        now += period;
        let clock = FrameClock {
            began: HostTime(now),
            target: HostTime(now + period),
            period,
        };
        let mut frame = Frame {
            commands: vec![],
            bytes: vec![],
        };
        let answer = world.frame(clock, &mut frame).unwrap();
        answer.inputs.admitted + answer.occupancy.entries
    };
    advance(&mut *world);
    for expected in [2, 3] {
        advance(&mut *world);
        assert_eq!(generation(), expected);
        assert_eq!(rx.try_recv(), Ok(()), "binding change");
    }
    for (event, count) in [(queued, 0), (AppleDeviceEvent::Shake(generation()), 1)] {
        world
            .admit(Input::Device {
                at: HostTime(0),
                event,
            })
            .unwrap();
        assert_eq!(advance(&mut *world), count);
    }
}
