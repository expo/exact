//! Contacts, hover, wheel, pinch and the described text of a `Surface` (LLP 1009).
use exact_gpu_surface::*;
use std::sync::Arc;

/// Keeps what it hears, and describes how much.
struct Ear(Vec<String>);
impl Surface for Ear {
    const PIPELINES: &'static [Pipeline] = &[];
    fn new(_cx: &mut Cx) -> Result<Self, Refusal> {
        Ok(Self(vec![]))
    }
    fn device(&mut self, _gpu: &mut Gpu<'_>) -> Result<(), Refusal> {
        Ok(())
    }
    fn input(&mut self, input: Input<'_>, cx: &mut Cx) {
        self.0.push(match input {
            Input::Message(text) => return cx.describe(text),
            Input::Pointer(p) if p.kind != PointerKind::Unknown => {
                format!("{:?} {:?}", p.phase, p.kind)
            }
            Input::Pointer(p) => format!("{:?} {} at {}", p.phase, p.contact, p.at[0]),
            Input::Wheel(w) => format!("wheel {:?} {}", w.phase, w.delta[1]),
            Input::Pinch(p) => format!("pinch {:?} {}", p.phase, p.scale),
            other => format!("{other:?}"),
        });
    }
    fn draw(&mut self, _view: &View, _gpu: &mut Gpu<'_>) -> Result<Next, Refusal> {
        Ok(Next::Rest)
    }
}
/// What a surface hears of these inputs. None hides it.
fn heard(inputs: &[Option<Input<'_>>]) -> Vec<String> {
    let mut stage = Stage::<Ear>::new().unwrap();
    for input in inputs {
        match input {
            Some(input) => stage.input(*input),
            None => stage.hide(true),
        }
    }
    stage.surface().0.clone()
}
fn pointer(phase: Phase, contact: u8, x: f32) -> Option<Input<'static>> {
    let pointer = Pointer::new(phase, [x, 0.0]);
    Some(Input::Pointer(Pointer { contact, ..pointer }))
}
fn wheel(phase: Option<Phase>, y: f32) -> Input<'static> {
    scroll(phase, y, false)
}
fn scroll(phase: Option<Phase>, y: f32, momentum: bool) -> Input<'static> {
    Input::Wheel(Wheel {
        at: [0.0; 2],
        delta: [0.0, y],
        precise: phase.is_some(),
        phase,
        momentum,
        modifiers: Modifiers::default(),
    })
}
fn pinch(phase: Phase, scale: f32) -> Input<'static> {
    let at = [0.0; 2];
    Input::Pinch(Pinch { at, scale, phase })
}

#[test]
fn each_finger_keeps_its_contact_until_it_ends() {
    let heard = heard(&[
        pointer(Phase::Down, 0, 1.0),
        pointer(Phase::Down, 1, 5.0),
        pointer(Phase::Move, 1, 6.0),
        pointer(Phase::Up, 0, 1.0),
        pointer(Phase::Move, 0, 2.0),
        pointer(Phase::Cancel, 1, 7.0),
        pointer(Phase::Down, 0, 3.0),
        Some(Input::Focus(false)),
    ]);
    let expected = [
        "Down 0 at 1",
        "Down 1 at 5",
        "Move 1 at 6",
        "Up 0 at 1",
        "Cancel 1 at 7",
        "Down 0 at 3",
        "Cancel 0 at 3",
        "Focus(false)",
    ];
    assert_eq!(heard, expected);
}

#[test]
fn a_mouse_hovers_between_presses_and_leaves_once() {
    let heard = heard(&[
        pointer(Phase::Leave, 0, 0.0),
        pointer(Phase::Hover, 0, 1.0),
        pointer(Phase::Down, 0, 1.0),
        pointer(Phase::Hover, 0, 2.0),
        pointer(Phase::Up, 0, 2.0),
        pointer(Phase::Leave, 0, 3.0),
        pointer(Phase::Leave, 0, 3.0),
    ]);
    let expected = ["Hover 0 at 1", "Down 0 at 1", "Up 0 at 2", "Leave 0 at 3"];
    assert_eq!(heard, expected);
}

#[test]
fn a_surface_that_hides_hears_the_end_of_everything() {
    let start = Phase::Down;
    let heard = heard(&[
        Some(wheel(Some(Phase::Move), 9.0)),
        pointer(Phase::Hover, 0, 4.0),
        pointer(start, 1, 5.0),
        Some(wheel(Some(start), 1.0)),
        Some(pinch(start, 2.0)),
        None,
        Some(wheel(None, 1.0)),
        Some(pinch(Phase::Up, 1.0)),
    ]);
    let expected = [
        "Hover 0 at 4",
        "Down 1 at 5",
        "wheel Some(Down) 1",
        "pinch Down 2",
        "Cancel 1 at 5",
        "wheel Some(Cancel) 0",
        "pinch Cancel 1",
        "Leave 0 at 4",
        "Visibility(false)",
    ];
    assert_eq!(heard, expected);
}

/// What waits for a frame thread that did not look while these steps came.
fn waits(steps: &[Input<'_>]) -> Vec<Input<'static>> {
    let link = Link::new(Arc::new(|| {}));
    steps.iter().for_each(|step| link.step(*step));
    let steps = link.take_steps();
    assert_eq!(link.take_steps(), []);
    steps
}

const CONTROL: Modifiers = Modifiers {
    shift: false,
    control: true,
    alt: false,
    meta: false,
};
fn with_control(step: Input<'static>) -> Input<'static> {
    let Input::Wheel(wheel) = step else {
        return step;
    };
    Input::Wheel(Wheel {
        modifiers: CONTROL,
        ..wheel
    })
}

#[test]
fn wheel_steps_with_other_modifiers_stay_apart() {
    let [plain, zoom] = [wheel(None, 1.0), with_control(wheel(None, 1.0))];
    let three = wheel(None, 3.0);
    // A busy surface finds one step for each set of modifiers.
    assert_eq!(
        waits(&[plain, zoom, plain, zoom, plain]),
        [three, with_control(wheel(None, 2.0))]
    );

    let [down, moved, up] = [Phase::Down, Phase::Move, Phase::Up].map(Some);
    let gesture = [
        wheel(down, 1.0),
        wheel(moved, 1.0),
        with_control(wheel(moved, 5.0)),
        wheel(moved, 2.0),
        with_control(wheel(up, 0.0)),
    ];
    let momentum = [
        scroll(down, 1.0, true),
        scroll(moved, 1.0, true),
        scroll(up, 0.0, true),
    ];
    let joined = [
        wheel(down, 1.0),
        wheel(moved, 3.0),
        with_control(wheel(moved, 5.0)),
        with_control(wheel(up, 0.0)),
    ];
    assert_eq!(
        waits(&[&gesture[..], &momentum].concat()),
        [&joined[..], &momentum].concat()
    );
}

#[test]
fn a_press_types_the_text_of_its_layout() {
    let key = |key, modifiers| Key {
        key,
        modifiers,
        ..Key::new("KeyE", true)
    };
    let none = Modifiers::default();
    let shift = Modifiers {
        shift: true,
        ..none
    };
    assert_eq!(key("é", none).text(), Some("é"));
    assert_eq!(key("E", shift).text(), Some("E"));
    assert_eq!(key("e", CONTROL).text(), None);
    for name in ["Enter", "Dead", "F1", ""] {
        assert_eq!(key(name, none).text(), None, "{name}");
    }
    let release = Key {
        down: false,
        ..key("é", none)
    };
    assert_eq!(release.text(), None);
}

#[test]
fn a_held_key_repeats_and_its_release_has_its_name() {
    let key = |down| {
        Some(Input::Key(Key {
            key: "é",
            modifiers: CONTROL,
            ..Key::new("KeyE", down)
        }))
    };
    let heard = |inputs: &[_]| {
        let heard = heard(inputs).into_iter();
        heard
            .map(|line| (line.contains("repeat: true"), line.contains("\"é\"")))
            .collect::<Vec<_>>()
    };
    let expected = [(false, true), (true, true), (false, true), (false, true)];
    assert_eq!(
        heard(&[key(true), key(true), key(false), key(true)]),
        expected
    );
    // A host need not name a release.
    let plain = Some(Input::Key(Key::new("KeyE", false)));
    assert_eq!(heard(&[key(true), plain]), [(false, true), (false, true)]);
    let lost = heard(&[key(true), Some(Input::Focus(false)), key(true), key(false)]);
    assert_eq!(lost, [(false, true), (false, true), (false, false)]);
}

#[test]
fn a_release_finds_room_when_presses_do_not() {
    let link = Link::new(Arc::new(|| {}));
    let codes: Vec<_> = (0..MAX_MESSAGES).map(|key| key.to_string()).collect();
    let press = |code: &str, down| link.key(Key::new(code, down));
    assert!(!press("0", false));
    let accepted = codes.iter().filter(|code| press(code, true)).count();
    assert_eq!(accepted, MAX_MESSAGES - 1);
    // A repeat without room is dropped, and stays the surface's.
    assert!(press("0", true));
    for code in &codes[..accepted] {
        assert!(press(code, false) && !press(code, false));
    }
    let typed = link.take_typed(false);
    assert_eq!(typed.len(), 2 * accepted);
    let last = Key::new(&codes[accepted - 1], false);
    assert_eq!(typed.last().unwrap().input(), Input::Key(last));
    for code in &codes[..accepted] {
        assert!(press(code, true));
    }
    assert!(link.release_keys());
    assert!(!link.release_keys());
    assert!(!press("0", false));
    assert_eq!(link.take_typed(false).len(), 2 * accepted);
    assert!(press("0", true));
}

#[test]
fn steps_of_one_phase_arrive_as_one() {
    let [down, moved, up] = [Phase::Down, Phase::Move, Phase::Up];
    let mut steps = vec![wheel(Some(down), 1.0)];
    steps.extend([wheel(Some(moved), 2.0); 200]);
    steps.extend([pinch(down, 1.0), pinch(moved, 2.0), pinch(moved, 3.0)]);
    steps.push(wheel(Some(up), 0.0));
    steps.extend([1.0, 2.0].map(|x| pointer(Phase::Hover, 0, x).unwrap()));
    let expected = [
        pointer(Phase::Hover, 0, 2.0).unwrap(),
        wheel(Some(down), 1.0),
        wheel(Some(moved), 400.0),
        wheel(Some(up), 0.0),
        pinch(down, 1.0),
        pinch(moved, 6.0),
    ];
    assert_eq!(waits(&steps), expected);
}

#[test]
fn a_scroll_and_its_momentum_stay_apart_and_later_gestures_become_one() {
    let phases = [Phase::Down, Phase::Move, Phase::Up];
    let gesture = |momentum| phases.map(|phase| scroll(Some(phase), 1.0, momentum));
    let mut steps = [gesture(false), gesture(true)].concat();
    assert_eq!(waits(&steps), steps);
    for _ in 0..98 {
        steps.extend(gesture(false));
        steps.push(wheel(None, 1.0));
    }
    // Every delta counts, and the last end stands.
    let left = waits(&steps);
    let sum = left.iter().map(|step| match step {
        Input::Wheel(wheel) => wheel.delta[1],
        _ => 0.0,
    });
    assert_eq!((left.len(), sum.sum()), (7, 398.0));
    assert_eq!(left[0], wheel(Some(Phase::Down), 1.0));
    assert_eq!(left[6], wheel(Some(Phase::Up), 1.0));
}

#[test]
fn the_reader_gets_the_newest_text() {
    let mut stage = Stage::<Ear>::new().unwrap();
    let long = "é".repeat(MAX_DESCRIPTION_BYTES);
    for (said, read) in [("one", "one"), (&long, &long[..MAX_DESCRIPTION_BYTES])] {
        stage.input(Input::Message("before"));
        stage.input(Input::Message(said));
        assert_eq!(stage.description().as_deref(), Some(read));
        assert_eq!(stage.description(), None);
    }
}

#[test]
fn a_busy_frame_keeps_contacts_in_order_and_has_room_for_their_ends() {
    use Phase::*;
    let sample = |phase, id, x| pointer(phase, id, x).unwrap();
    let mut steps = vec![sample(Down, 0, 1.), sample(Down, 1, 2.)];
    steps.extend((0..500).map(|i| sample(Move, 0, i as f32)));
    steps.extend([
        sample(Cancel, 0, 5.),
        sample(Cancel, 1, 6.),
        pinch(Down, 1.),
    ]);
    let got = waits(&steps);
    assert_eq!(got[..4], steps[..4]);
    assert!(got.len() <= 257);
    assert_eq!(got[got.len() - 3..], steps[steps.len() - 3..]);
}

#[test]
fn contact_zero_keeps_its_device_when_cancelled() {
    for kind in [PointerKind::Mouse, PointerKind::Touch, PointerKind::Pen] {
        let mut point = Pointer::new(Phase::Down, [0.; 2]);
        point.kind = kind;
        assert_eq!(
            heard(&[Some(Input::Pointer(point)), None])[..2],
            [format!("Down {kind:?}"), format!("Cancel {kind:?}")]
        );
    }
}
