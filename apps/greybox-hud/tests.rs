use super::*;
use exact_gpu_device::Recorder;
use PointerPhase::{Down, Up};

#[derive(Default)]
struct Recording {
    order: Vec<&'static str>,
    pixels: Vec<u8>,
}

impl Target for &mut Recording {
    fn blit(&mut self) {
        self.order.push("world");
    }

    fn has_panel(&self) -> bool {
        !self.pixels.is_empty()
    }

    fn upload(&mut self, pixels: &[u8]) {
        self.order.push("upload");
        self.pixels = pixels.to_vec();
    }

    fn overlay(&mut self, width: u32, height: u32) {
        assert_eq!((width, height), (256, 56));
        self.order.push("hud");
    }

    fn present(self) {
        self.order.push("present");
    }
}

fn picture<'a>(game: &mut Game<Recorder>, recording: &'a mut Recording, upload: bool) -> &'a [u8] {
    assert!(game.gpu.frames().last().unwrap().picture().is_some());
    recording.order.clear();
    compose(&mut *recording, &mut game.hud);
    if upload {
        assert_eq!(recording.order, ["world", "upload", "hud", "present"]);
    } else {
        assert_eq!(recording.order, ["world", "hud", "present"]);
    }
    assert_eq!(recording.pixels.len(), 256 * 56 * 4);
    &recording.pixels
}

fn game() -> Game<Recorder> {
    let mut device = Recorder::new(0, Default::default());
    device.attach(SURFACE);
    let mut game = Game::with_device(device);
    game.view(640, 360);
    game
}

#[test]
fn contract_over_world() {
    let mut game = game();
    let mut recording = Recording::default();
    game.draw(0);
    game.draw(PERIOD);
    let initial = picture(&mut game, &mut recording, true).to_vec();
    picture(&mut game, &mut recording, false);
    let text = |game: &Game<Recorder>, name| game.hud.host.text(name).unwrap();
    assert_eq!(text(&game, "count"), "Beacons 0");
    game.input(DeviceEvent::Key("KeyW".into(), true), 2 * PERIOD);
    for n in 2..92 {
        game.draw(n * PERIOD);
    }
    game.input(DeviceEvent::Key("KeyW".into(), false), 92 * PERIOD);

    // At the beacon, a leaked press of Pause would light it.
    let press = |game: &mut Game<Recorder>, n: u64| {
        for phase in [Down, Up] {
            game.pointer([48., 24.], phase, n * PERIOD);
        }
    };
    let tick = |game: &Game<Recorder>| game.world.session().sim().unwrap().tick();
    let stopped = tick(&game);
    press(&mut game, 92);
    assert!(game.paused);
    for n in 92..102 {
        assert!(!game.draw(n * PERIOD));
    }
    assert_eq!(tick(&game), stopped);
    assert!(picture(&mut game, &mut recording, true) != initial);
    picture(&mut game, &mut recording, false);
    assert_eq!(text(&game, "label"), "Resume");
    press(&mut game, 102);
    for n in 102..106 {
        game.draw(n * PERIOD);
    }
    assert!(tick(&game) > stopped);
    assert!(picture(&mut game, &mut recording, true) == initial);
    assert_eq!(text(&game, "count"), "Beacons 0");
    assert_eq!(text(&game, "label"), "Pause");

    // The count leaves a tap to Grey Box.
    game.pointer([170., 24.], Down, 106 * PERIOD);
    game.draw(106 * PERIOD);
    game.pointer([170., 24.], Up, 107 * PERIOD);
    for n in 107..110 {
        game.draw(n * PERIOD);
    }
    assert_eq!(game.record, r#"{"beacons":{"beacons":1}}"#);
    let lit = picture(&mut game, &mut recording, true).to_vec();
    assert_eq!(text(&game, "count"), "Beacons 1");
    assert!(lit != initial);

    game.pointer([48., 24.], Down, 110 * PERIOD);
    game.hide(110 * PERIOD);
    game.view(800, 450);
    game.world
        .state(Event::Show, WallTime(111 * PERIOD))
        .unwrap();
    game.pointer([48., 24.], Up, 111 * PERIOD);
    assert!(!game.paused);
    game.draw(111 * PERIOD);
    assert!(picture(&mut game, &mut recording, false) == lit);
    press(&mut game, 112);
    assert!(game.paused);
}

#[test]
fn press_before_first_picture() {
    let mut game = game();
    for phase in [Down, Up] {
        game.pointer([48., 24.], phase, 0);
    }
    assert!(game.paused);
    assert_eq!(game.hud.host.text("label").unwrap(), "Resume");
}

#[test]
fn drag_across_window_edge() {
    use winit::event::{DeviceId, ElementState, MouseButton};
    let device_id = DeviceId::dummy();
    let moved = |x| WindowEvent::CursorMoved {
        device_id,
        position: winit::dpi::PhysicalPosition::new(x, 24.),
    };
    let button = |state| WindowEvent::MouseInput {
        device_id,
        button: MouseButton::Left,
        state,
    };
    let left = WindowEvent::CursorLeft { device_id };
    let mut game = game();
    game.mouse(moved(48.), 0);
    game.mouse(button(ElementState::Pressed), 0);
    game.mouse(left.clone(), 0);
    assert!(game.hud.host.pointer_pressed());
    game.mouse(moved(48.), 0);
    game.mouse(button(ElementState::Released), 0);
    assert!(game.paused);

    game.mouse(button(ElementState::Pressed), 0);
    game.mouse(left.clone(), 0);
    game.mouse(button(ElementState::Released), 0);
    assert!(game.paused);
    assert!(!game.hud.host.pointer_pressed());

    game.shortcut(0);
    assert!(!game.paused);
    game.mouse(moved(170.), 0);
    game.mouse(button(ElementState::Pressed), 0);
    game.mouse(left, 0);
    assert!(game.contact.is_some());
    game.mouse(WindowEvent::Focused(false), 0);
    assert!(game.contact.is_none());
}

#[test]
fn shortcut_ends_world_contact() {
    let mut game = game();
    game.pointer([170., 24.], Down, 0);
    game.shortcut(PERIOD);
    assert!(game.paused);
    let answer = game
        .world
        .frame(
            FrameClock {
                began: HostTime(PERIOD),
                target: HostTime(2 * PERIOD),
                period: PERIOD,
            },
            &mut Frame {
                commands: vec![],
                bytes: vec![],
            },
        )
        .unwrap();
    // Interrupt marks queued device samples released but keeps their stamps.
    assert_eq!(answer.occupancy.entries, 2, "expected Down and Cancel");
}

#[test]
fn panel_requires_copy_destination() {
    use wgpu::TextureUsages as Usage;
    assert!(surface_usage(Usage::RENDER_ATTACHMENT).is_err());
    let supported = Usage::RENDER_ATTACHMENT | Usage::COPY_DST;
    assert_eq!(surface_usage(supported).unwrap(), supported);
}
