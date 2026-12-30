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

    fn overlay(&mut self, panel: Panel<'_>) {
        self.order.push("hud");
        self.pixels.extend_from_slice(panel.pixels);
    }

    fn present(self) {
        self.order.push("present");
    }
}

fn picture(game: &mut Game<Recorder>) -> Vec<u8> {
    assert!(game.gpu.frames().last().unwrap().picture().is_some());
    let mut recording = Recording::default();
    compose(&mut recording, &mut game.hud);
    assert_eq!(recording.order, ["world", "hud", "present"]);
    assert_eq!(recording.pixels.len(), 256 * 56 * 4);
    recording.pixels
}

#[test]
fn contract_over_world() {
    let mut device = Recorder::new(0, Default::default());
    device.attach(SURFACE);
    let mut game = Game::with_device(device);
    game.view(640, 360);
    game.draw(0);
    game.draw(PERIOD);
    let initial = picture(&mut game);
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
    assert!(picture(&mut game) != initial);
    assert_eq!(text(&game, "label"), "Resume");
    press(&mut game, 102);
    for n in 102..106 {
        game.draw(n * PERIOD);
    }
    assert!(tick(&game) > stopped);
    assert!(picture(&mut game) == initial);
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
    let lit = picture(&mut game);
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
    assert!(picture(&mut game) == lit);
    press(&mut game, 112);
    assert!(game.paused);
}
