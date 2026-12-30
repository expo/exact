//! A hosted world and a shake: a host that has not said it recognizes one is
//! refused bindings that name it, one that has hears whether to read the device's
//! motion, and one shake is one press while the world has focus.
use exact_game_host::{
    Format, Frame, FrameClock, HostTime, Input as HostInput, Made, Refusal, ViewFacts, WallTime,
    World as HostWorld,
};
use exact_game_hosted::{DeviceEvent, HostedWorld};
use exact_game_session::{core::*, Bindings, Origin, Session};
use std::{cell::RefCell, rc::Rc};

const PERIOD: u64 = 16_666_667;

#[derive(Clone, Copy, Default, Data)]
struct Rolls(u32);
components! { resources: [Rolls] }

struct Roll;
impl Game for Roll {
    type Args = ();
    fn registration() -> Registration {
        Registration::new().list(list()).list(exact_game_2d::list())
    }
    fn setup(w: &mut World, _: &()) {
        w.insert_resource(Rolls(0));
    }
    fn tick(w: &mut World, input: &Input, _: &()) {
        if input.player(Player(0)).pressed("roll") {
            w.resource_mut::<Rolls>().0 += 1;
        }
    }
    fn view(_: &Read, view: &mut ViewTick) {
        view.camera(Camera::new(math::Pose::IDENTITY, Lens::orthographic(4.0)));
    }
    fn present(_: &Read, _: &mut Present, _: &Settings) {}
}

fn bindings(controls: &[&str]) -> Bindings {
    let mut bindings = Bindings::new();
    for control in controls {
        bindings.bind_action(Player(0), "roll", control).unwrap();
    }
    bindings
}

fn hosted(controls: &[&str]) -> HostedWorld {
    let mut session = Session::new(0, 0);
    session
        .make(|| Ok(Origin::of::<Roll>(Identity::default(), vec![], 0, |_| {})))
        .unwrap();
    session.devices(bindings(controls)).unwrap();
    HostedWorld::new(session, None).unwrap()
}

fn ready(made: Result<Made<DeviceEvent>, Refusal>) -> Box<dyn HostWorld<DeviceEvent>> {
    match made.unwrap() {
        Made::Ready { world, .. } => world,
        Made::SetAside { why, .. } => panic!("{}", why.0),
    }
}

/// Runs a sixth of a second and returns the rolls so far.
fn run(world: &mut dyn HostWorld<DeviceEvent>, from: &mut u64) -> String {
    for _ in 0..10 {
        let mut frame = Frame {
            commands: vec![],
            bytes: vec![],
        };
        let clock = FrameClock {
            began: HostTime(*from * PERIOD),
            target: HostTime((*from + 1) * PERIOD),
            period: PERIOD,
        };
        world.frame(clock, &mut frame).unwrap();
        *from += 1;
    }
    let mut record = String::new();
    world.record(&mut record).unwrap();
    record
}

#[test]
fn a_host_that_reads_no_motion_refuses_shake_by_name() {
    let Err(Refusal(why)) = hosted(&["Space", "Shake"]).into_made(None, WallTime(0)) else {
        panic!("the world was made")
    };
    assert!(why.contains("recognizes no shake"), "{why}");
    ready(hosted(&["Space"]).into_made(None, WallTime(0)));
}

/// A readback host drives a world it never passes to `into_made`.
#[test]
fn a_host_that_mounts_a_world_itself_states_a_shake_too() {
    let mount = |world: &mut HostedWorld| world.shaders(Format::Rgba8Unorm, 0, &mut |_| Ok(()));
    let mut unstated = hosted(&["Space", "Shake"]);
    let Refusal(why) = mount(&mut unstated).unwrap_err();
    assert!(why.contains("recognizes no shake"), "{why}");
    mount(&mut hosted(&["Space"])).unwrap();
    let mut stated = hosted(&["Space", "Shake"]);
    stated.set_shake(|_| ());
    mount(&mut stated).unwrap();
}

#[test]
fn only_bindings_that_name_shake_ask_for_motion() {
    for (controls, told) in [(&["Space"][..], vec![]), (&["Space", "Shake"], vec![true])] {
        let heard = Rc::new(RefCell::new(vec![]));
        let mut world = hosted(controls);
        let hears = heard.clone();
        world.set_shake(move |wanted| hears.borrow_mut().push(wanted));
        let mut world = ready(world.into_made(None, WallTime(0)));
        start(&mut *world);
        run(&mut *world, &mut 1);
        assert_eq!(*heard.borrow(), told, "{controls:?}");
    }
}

fn start(world: &mut dyn HostWorld<DeviceEvent>) {
    world
        .shaders(Format::Rgba8Unorm, 0, &mut |_| Ok(()))
        .unwrap();
    world
        .view(ViewFacts {
            points: [64.; 2],
            scale: 1.,
            safe: [0.; 4],
        })
        .unwrap();
}

#[test]
fn a_shake_rolls_once_and_only_in_front() {
    let mut world =
        hosted(&["Shake"]).with_record(|sim| Some(sim.world().resource::<Rolls>().0.to_string()));
    world.set_shake(|_| ());
    let mut world = ready(world.into_made(None, WallTime(0)));
    start(&mut *world);
    let mut now = 1;
    let shake = |world: &mut dyn HostWorld<DeviceEvent>, now: u64| {
        world
            .admit(HostInput::Device {
                at: HostTime(now * PERIOD),
                event: DeviceEvent::Shake,
            })
            .unwrap()
    };
    assert_eq!(run(&mut *world, &mut now), "0");
    shake(&mut *world, now);
    assert_eq!(run(&mut *world, &mut now), "1");
    for (on, rolls) in [(false, "1"), (true, "2")] {
        let at = HostTime(now * PERIOD);
        world.admit(HostInput::Focus { at, focused: on }).unwrap();
        shake(&mut *world, now);
        assert_eq!(run(&mut *world, &mut now), rolls);
    }
}
