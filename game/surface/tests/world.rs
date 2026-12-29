//! The adapter's side of a mount: what a host sees of an app's `Surface` (LLP 1009).
use exact_game_host::{
    Event, Format, Frame, FrameAnswer, FrameClock, HostTime, Input, Level, Made, Next, ViewFacts,
    WallTime, World,
};
use exact_game_surface::{make, HostEvent};
use exact_gpu_device::{NoticeWake, Refusal as Refused, Reply, ReplyBody, SubmissionId, SurfaceId};
use exact_gpu_surface::{
    self as surface, Arg, Args, Boxes, Cx, Gpu, Key, Link, Phase, Pipeline, Pointer, Refusal,
    Surface, View,
};
use std::sync::Arc;

struct Tap;
impl HostEvent for Tap {
    fn input(&self) -> Option<surface::Input<'_>> {
        let pointer = Pointer::new(Phase::Down, [0.0; 2]);
        Some(surface::Input::Pointer(pointer))
    }
}

/// Publishes how often it drew, and wakes itself when told to.
struct Counter<const ARGUED: bool = false> {
    waker: surface::Waker,
    draws: usize,
    /// What `size` was at each call of `args`.
    sizes: Vec<f64>,
}
impl<const ARGUED: bool> Surface for Counter<ARGUED> {
    const ARGS: &'static [Arg] = if ARGUED { &[Arg::number("size")] } else { &[] };
    const PIPELINES: &'static [Pipeline] = &[];
    fn new(cx: &mut Cx) -> Result<Self, Refusal> {
        let waker = cx.waker();
        Ok(Self {
            waker,
            draws: 0,
            sizes: vec![],
        })
    }
    fn device(&mut self, _gpu: &mut Gpu<'_>) -> Result<(), Refusal> {
        Ok(())
    }
    fn args(&mut self, args: &Args, _cx: &mut Cx) -> Result<(), Refusal> {
        self.sizes.push(args.number("size")?);
        match self.sizes.last() {
            Some(0.0) => Err("no room".into()),
            _ => Ok(()),
        }
    }
    fn input(&mut self, input: surface::Input<'_>, cx: &mut Cx) {
        match input {
            surface::Input::Edit(edit) => cx.send(format!("{edit:?}")).unwrap(),
            surface::Input::Key(key) => cx.send(format!("{} {}", key.code, key.down)).unwrap(),
            surface::Input::Visibility(visible) => cx.send(visible.to_string()).unwrap(),
            surface::Input::Message("sizes") => cx
                .publish(format!("{{\"sizes\":{:?}}}", self.sizes))
                .unwrap(),
            surface::Input::Message("wake") => self.waker.wake(),
            surface::Input::Message("fill") => {
                let pad = "x".repeat(surface::MAX_RECORD_BYTES - 8);
                cx.publish(format!("{{\"a\":\"{pad}\"}}")).unwrap();
            }
            _ => cx.publish(format!("{{\"draws\":{}}}", self.draws)).unwrap(),
        }
    }
    fn draw(&mut self, _view: &View, gpu: &mut Gpu<'_>) -> Result<surface::Next, Refusal> {
        self.draws += 1;
        gpu.pass([1.0; 4], |_| {})?;
        Ok(surface::Next::Rest)
    }
}

struct Host {
    world: Box<dyn World<Tap>>,
    wake: NoticeWake,
    link: Link,
    frame: Frame,
    at: u64,
}
impl Host {
    fn new() -> Self {
        Self::of::<Counter>()
    }
    fn of<S: Surface + 'static>() -> Self {
        let wake = NoticeWake::default();
        let link = Link::new(Arc::new(|| {}));
        let made = make::<S, Tap>("counter", None, wake.clone(), link.clone(), || {
            Box::new(Boxes)
        });
        let Ok(Made::Ready { mut world, .. }) = made else {
            panic!("a surface keeps nothing to set aside");
        };
        let register = &mut |_: &[u8]| Ok(());
        world.shaders(Format::Bgra8Unorm, 0, register).unwrap();
        let (points, scale, safe) = ([8.0; 2], 2.0, [0.0; 4]);
        let size = world.view(ViewFacts {
            points,
            scale,
            safe,
        });
        assert_eq!(size, Ok([16; 2]));
        let (commands, bytes) = (vec![], vec![]);
        let frame = Frame { commands, bytes };
        Self {
            world,
            wake,
            link,
            frame,
            at: 0,
        }
    }
    /// Passes one argument, as an engine writes it.
    fn pass(&self, name: &str, kind: &str, value: f64) {
        let mut bytes = vec![];
        for field in [name.as_bytes(), kind.as_bytes(), &value.to_le_bytes()] {
            bytes.extend((field.len() as u32).to_le_bytes());
            bytes.extend(field);
        }
        self.link.set_args(&bytes);
    }
    fn frame(&mut self) -> FrameAnswer {
        self.at += 1;
        self.frame.commands.clear();
        let clock = FrameClock {
            began: HostTime(self.at),
            target: HostTime(self.at),
            period: 1,
        };
        self.world.frame(clock, &mut self.frame).unwrap()
    }
    fn record(&mut self) -> Option<String> {
        let mut out = String::new();
        let answer = self.world.record(&mut out).unwrap();
        answer.sequence.map(|_| out)
    }
    fn post(&mut self, text: &str) {
        let at = HostTime(self.at);
        self.world.admit(Input::Post { at, text }).unwrap();
    }
    fn reply(&mut self, body: ReplyBody) {
        self.world.replies(&[Reply {
            submission: SubmissionId(1),
            generation: 0,
            body,
        }]);
    }
}

#[test]
fn a_hidden_surface_waits_for_both_the_window_and_the_app() {
    let mut host = Host::new();
    for (event, message) in [
        (Event::Hide, Some("false")),
        (Event::Interrupt, None),
        (Event::Show, None),
        (Event::Restore, Some("true")),
    ] {
        host.world.state(event, WallTime(0)).unwrap();
        assert_eq!(host.link.take_message().as_deref(), message);
    }
}

#[test]
fn each_input_is_counted_once_and_leaves_the_queue_empty() {
    let mut host = Host::new();
    let event = Tap;
    let at = HostTime(0);
    host.world.admit(Input::Device { at, event }).unwrap();
    host.post("hello");
    let answer = host.frame();
    assert_eq!((answer.inputs.admitted, answer.occupancy.entries), (2, 0));
    assert_eq!(host.frame().inputs.admitted, 0);
}

#[test]
fn a_skipped_picture_is_presented_again_without_a_draw() {
    let mut host = Host::new();
    let picture = host.frame().picture;
    assert!(picture.is_some());
    assert_eq!(host.frame().picture, None);
    let surface = SurfaceId(0);
    host.reply(ReplyBody::PresentSkipped { surface });
    assert!(host.wake.take_draw());
    assert_eq!(host.frame().picture, picture);
    assert!(host.frame.commands.is_empty());
    host.post("");
    assert_eq!(host.record().unwrap(), "{\"draws\":1}");
}

#[test]
fn a_wake_asks_the_mount_for_a_frame() {
    let mut host = Host::new();
    assert_eq!(host.frame().next, Next::Rest);
    host.post("wake");
    assert!(host.wake.take_draw());
    assert!(host.frame().picture.is_some());
}

#[test]
fn refused_commands_end_the_surface_at_recovery() {
    let mut host = Host::new();
    let reason = "missing buffer".to_string();
    host.reply(ReplyBody::Refused(Refused {
        command_index: 3,
        reason,
    }));
    host.world.state(Event::Lose, WallTime(0)).unwrap();
    let why = host.world.state(Event::Recover, WallTime(0)).unwrap_err();
    assert_eq!(why.0, "command 3: missing buffer");
}

#[test]
fn commands_refused_by_a_lost_device_are_drawn_again() {
    let refused = || {
        ReplyBody::Refused(Refused {
            command_index: 6,
            reason: "device lost".into(),
        })
    };
    let lost = || ReplyBody::DeviceLost { generation: 1 };
    for replies in [[refused(), lost()], [lost(), refused()]] {
        let mut host = Host::new();
        for body in replies {
            host.reply(body);
        }
        host.world.state(Event::Lose, WallTime(0)).unwrap();
        host.world.state(Event::Recover, WallTime(0)).unwrap();
        // The next refusal is the new device's own.
        host.reply(refused());
        host.world.state(Event::Recover, WallTime(0)).unwrap_err();
    }
}

#[test]
fn a_record_carries_the_least_privileged_post() {
    let mut host = Host::new();
    host.post("");
    assert_eq!(host.record().unwrap(), "{\"draws\":0}");
    host.post("\u{1}origin:tool\u{1}wake");
    let marked = "{\"_origin\":\"tool\",\"draws\":0}";
    assert_eq!(host.record().unwrap(), marked);
    assert_eq!(host.record(), None);
}

#[test]
fn a_record_that_is_too_long_with_its_mark_is_refused_once() {
    let mut host = Host::new();
    host.post("fill");
    assert_eq!(host.record().unwrap().len(), surface::MAX_RECORD_BYTES);
    host.post("\u{1}origin:tool\u{1}wake");
    let why = host.world.record(&mut String::new()).unwrap_err();
    assert!(why.0.contains("with its mark"), "{why:?}");
    assert_eq!(host.record(), None);
    host.post("");
    let marked = "{\"_origin\":\"tool\",\"draws\":0}";
    assert_eq!(host.record().unwrap(), marked);
}

#[test]
fn a_surface_runs_at_120_hz_and_keeps_nothing() {
    let mut host = Host::new();
    assert_eq!(host.frame().max_hz.get(), 120);
    host.world.pressure(Level::Nominal, Level::Serious);
    assert_eq!(host.frame().max_hz.get(), 30);
    assert_eq!(host.world.save(WallTime(0)), Ok(Vec::new()));
}

#[test]
fn a_surface_hears_the_last_of_the_arguments_before_a_frame() {
    let mut host = Host::of::<Counter<true>>();
    assert_eq!(host.frame().picture, None);
    for size in 1..=10 {
        host.pass("size", "number", size.into());
    }
    assert!(host.frame().picture.is_some());
    assert_eq!(host.frame().picture, None);
    host.pass("size", "number", 10.0);
    assert_eq!(host.frame().picture, None);
    host.post("sizes");
    assert_eq!(host.record().unwrap(), "{\"sizes\":[10.0]}");
}

#[test]
fn a_post_finds_the_arguments_of_its_turn() {
    let mut host = Host::of::<Counter<true>>();
    host.pass("size", "number", 1.0);
    host.frame();
    host.pass("size", "number", 2.0);
    host.post("sizes");
    assert_eq!(host.record().unwrap(), "{\"sizes\":[1.0, 2.0]}");
}

#[test]
fn an_edit_that_passes_other_arguments_leaves_the_surface_as_it_was() {
    let mut host = Host::of::<Counter<true>>();
    host.link.set_args(&[]);
    assert_eq!(host.frame().picture, None);
    let answer = host.world.record(&mut String::new()).unwrap();
    assert_eq!(
        answer.refused[0].0,
        "surface counter takes size. Pass size."
    );

    let mut host = Host::of::<Counter<true>>();
    host.pass("size", "number", 1.0);
    host.frame();
    host.pass("sise", "number", 2.0);
    assert_eq!(host.frame().picture, None);
    let answer = host.world.record(&mut String::new()).unwrap();
    let expected = "surface counter takes size, not sise.";
    assert_eq!(answer.refused[0].0, expected);
    host.post("sizes");
    assert_eq!(host.record().unwrap(), "{\"sizes\":[1.0]}");
}

#[test]
fn arguments_that_a_surface_refuses_end_it() {
    let mut host = Host::of::<Counter<true>>();
    host.pass("size", "number", 0.0);
    let (at, period) = (HostTime(1), 1);
    let clock = FrameClock {
        began: at,
        target: at,
        period,
    };
    let why = host.world.frame(clock, &mut host.frame).unwrap_err();
    assert_eq!(why.why.0, "no room");
}

#[cfg(feature = "edits")]
#[test]
fn a_busy_frame_keeps_edits_in_order_and_room_to_cancel() {
    use surface::{Edit, MAX_MESSAGES, MAX_MESSAGE_BYTES};
    let mut host = Host::new();
    let link = host.link.clone();
    let edits = [
        Edit::Compose {
            text: "e".into(),
            marked: [0, 1],
        },
        Edit::Commit("é".into()),
        Edit::Delete {
            before: 1,
            after: 0,
            code_points: true,
        },
    ];
    for edit in &edits {
        assert!(link.edit(edit.clone()));
    }
    host.frame();
    for edit in edits {
        assert_eq!(link.take_message().unwrap(), format!("{edit:?}"));
    }
    host.frame();
    assert_eq!(link.take_message(), None);
    assert!(link.edit(Edit::Commit("x".repeat(MAX_MESSAGE_BYTES))));
    assert!(!link.edit(Edit::Commit("y".into())));
    link.take_typed(false);
    for _ in 1..MAX_MESSAGES {
        assert!(link.edit(Edit::Compose {
            text: "a".into(),
            marked: [0, 1]
        }));
    }
    assert!(!link.edit(Edit::Commit("z".into())));
    assert!(link.edit(Edit::Commit(String::new())));
    assert!(link.edit(Edit::Commit(String::new())));
    assert_eq!(link.take_typed(false).len(), MAX_MESSAGES);
}

#[test]
fn a_key_waits_for_the_focus_and_the_window_before_it() {
    let mut host = Host::new();
    let link = host.link.clone();
    let types = |code| [true, false].map(|down| assert!(link.key(Key::new(code, down))));
    let heard = || std::iter::from_fn(|| link.take_message()).collect::<Vec<_>>();
    let at = HostTime(0);
    let focus = |focused| Input::Focus { at, focused };

    types("KeyA");
    host.world.admit(focus(false)).unwrap();
    assert_eq!(heard(), ["KeyA true", "KeyA false"]);
    types("KeyB");
    host.post("sizes");
    host.world.admit(focus(true)).unwrap();
    assert_eq!(heard(), [""; 0]);
    host.world.admit(focus(false)).unwrap();
    assert_eq!(heard(), ["KeyB true", "KeyB false"]);
    host.world.admit(focus(true)).unwrap();

    host.world.state(Event::Hide, WallTime(0)).unwrap();
    types("KeyC");
    host.post("sizes");
    host.world.state(Event::Show, WallTime(0)).unwrap();
    host.frame();
    assert_eq!(heard(), ["false", "true", "KeyC true", "KeyC false"]);

    // What comes before the surface goes away never waits for its return.
    types("KeyD");
    host.world.state(Event::Hide, WallTime(0)).unwrap();
    assert_eq!(heard(), ["KeyD true", "KeyD false", "false"]);
    types("KeyE");
    host.world.admit(focus(false)).unwrap();
    host.world.state(Event::Show, WallTime(0)).unwrap();
    host.world.admit(focus(true)).unwrap();
    host.frame();
    assert_eq!(heard(), ["true"]);
}

#[cfg(feature = "capture")]
#[test]
fn a_silent_display_releases_its_capture_before_parking() {
    use exact_game_mount::{channel_on, Forecast, Launch, Mount, Turn};
    use exact_gpu_device::Recorder;
    use std::{cell::Cell, rc::Rc, sync::mpsc, time::Duration};

    let wake = NoticeWake::default();
    let (handle, notices) = channel_on(wake.clone());
    let handle = std::cell::RefCell::new(handle);
    let link = Link::new(Arc::new(|| {}));
    let (send, answer) = mpsc::channel();
    let now = Rc::new(Cell::new(0));
    let clock = now.clone();
    let host = Forecast::with_clock(
        1.try_into().unwrap(),
        WallTime(0),
        move || clock.get(),
        move |delay| match delay {
            Some(d) => now.set(now.get() + d.as_nanos() as u64),
            None => {
                assert_eq!(answer.try_recv(), Err(mpsc::TryRecvError::Disconnected));
                handle.borrow_mut().unmount(WallTime(1), false).unwrap();
            }
        },
    );
    let launch = Launch {
        make: |_: &str, _: Option<&[u8]>, _: WallTime| {
            make::<Counter, Tap>("counter", None, wake.clone(), link.clone(), || {
                Box::new(Boxes)
            })
        },
        args: "{}",
        kept: None,
        at: WallTime(0),
        window: (),
        facts: ViewFacts {
            points: [8.0; 2],
            scale: 1.0,
            safe: [0.0; 4],
        },
    };
    let mut mount = Mount::open(host, Recorder::new(1, Default::default()), notices, launch)
        .unwrap()
        .unwrap();
    assert!(matches!(
        mount.turn(Duration::from_secs(1)).unwrap(),
        Turn::Frame(_)
    ));
    link.capture(Box::new(move |_, _, _| send.send(()).unwrap()));
    wake.request_draw();
    mount
        .run_with_draw_cancellation(Duration::ZERO, || drop(link.take_captures()))
        .unwrap();
}
