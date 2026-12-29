//! A shake of the device as a control: one press and release of the action bound
//! to it, whatever else is bound, and nothing where nothing is.
use exact_game_core::{InputEvent, InputKind, Player, Tick};
use exact_game_input::{Bindings, ConnectionId, Control, Device, DeviceKind, Hub, RawEvent};

const P0: Player = Player(0);

fn bound(controls: &[&str]) -> Bindings {
    let mut bindings = Bindings::new();
    for control in controls {
        bindings.bind_action(P0, "roll", control).unwrap();
    }
    bindings
}

fn shaken(hub: &mut Hub, at: u64) -> Vec<InputKind> {
    let mut out = vec![];
    hub.shake(P0, Tick(at), &mut out).unwrap();
    assert!(out.iter().all(|e: &InputEvent| e.at == Tick(at)));
    out.into_iter().map(|e| e.kind).collect()
}

#[test]
fn one_shake_presses_and_releases_its_action_once() {
    let mut hub = Hub::new(bound(&["Space", "Shake"]));
    let roll = [
        InputKind::Pressed("roll".into()),
        InputKind::Released("roll".into()),
    ];
    assert_eq!(shaken(&mut hub, 3), roll);
    assert_eq!(shaken(&mut hub, 4), roll);
    assert!(hub.holding(Tick(4)).is_empty());
}

#[test]
fn a_shake_adds_nothing_to_an_action_held_down_or_unbound() {
    let mut hub = Hub::new(bound(&["Space", "Shake"]));
    let keys = ConnectionId(1);
    hub.join(keys, Device::keyboard("keys"), Some(P0), Tick(1))
        .unwrap();
    let key = |down| RawEvent::Key {
        code: "Space".into(),
        down,
    };
    hub.raw(keys, key(true), Tick(1));
    assert!(shaken(&mut hub, 2).is_empty());
    assert_eq!(hub.raw(keys, key(false), Tick(3)).len(), 1);

    let mut hub = Hub::new(bound(&["Space"]));
    assert!(shaken(&mut hub, 1).is_empty());
}

#[test]
fn a_stale_shake_is_refused() {
    let mut hub = Hub::new(bound(&["Shake"]));
    shaken(&mut hub, 5);
    assert!(hub.shake(P0, Tick(4), &mut vec![]).is_err());
}

#[test]
fn shake_is_no_pointer_input() {
    let bindings = bound(&["Shake"]);
    assert!(bindings.wants_shake(P0));
    assert!(!bindings.wants_shake(Player(1)));
    assert!(!bindings.wants_pointer(P0));
    assert!(!bindings.wants_wheel(P0));
    assert!(!bound(&["WheelUp"]).wants_shake(P0));

    let prompt = Hub::new(bindings.clone()).prompt(P0, "roll").unwrap();
    assert_eq!(
        (prompt.kind, &*prompt.control),
        (DeviceKind::Motion, "Shake")
    );
    assert_eq!(Control::parse("Shake").unwrap().as_str(), "Shake");
    assert_eq!(Bindings::parse(&bindings.to_text()).unwrap(), bindings);
}

#[test]
fn shake_is_no_axis() {
    assert!(bound(&[])
        .bind_axis(P0, "aim", "Shake", Default::default())
        .is_err());
}
