//! `visibility` steps: whatever lies between `hidden` and `visible` is visible.

use crate::keyframed;
use exact_motion::{Change, Engine, Property, Transitions, Value};

const NODE: u64 = 7;

fn engine(transition: &str, visible: bool) -> Engine {
    let mut e = Engine::new();
    let list = Transitions::parse(transition).unwrap();
    e.set_transitions(NODE, list).unwrap();
    set(&mut e, visible);
    e
}

fn set(e: &mut Engine, visible: bool) {
    e.observe(Change {
        node: NODE,
        property: Property::Visibility,
        value: Value::scalar(f64::from(visible)),
        velocity: None,
    })
    .unwrap();
}

/// What each time shows. Only 0 and 1 are ever presented.
fn shows(e: &mut Engine, times: &[(f64, bool)]) {
    for &(now, visible) in times {
        e.advance(now).unwrap();
        let shown = e.value(NODE, Property::Visibility).unwrap();
        assert_eq!(shown, Value::scalar(f64::from(visible)), "at {now}");
    }
}

#[test]
fn a_delay_keeps_a_closing_box_until_its_end() {
    let mut e = engine("visibility 0s 600ms", true);
    set(&mut e, false);
    assert_eq!(e.next_change(), Some(0.6), "a delay needs no frames");
    shows(&mut e, &[(0., true), (0.599, true), (0.6, false)]);
    assert!(e.quiescent());
}

#[test]
fn opening_again_during_the_delay_keeps_the_box() {
    let mut e = engine("visibility 0s 600ms", true);
    set(&mut e, false);
    shows(&mut e, &[(0.3, true)]);
    set(&mut e, true);
    assert_eq!(e.next_change(), None);
    shows(&mut e, &[(0.6, true), (2., true)]);
}

#[test]
fn a_duration_shows_the_box_from_its_start_and_to_its_end() {
    let mut e = engine("visibility 1s linear", false);
    set(&mut e, true);
    shows(&mut e, &[(0., false), (0.01, true), (1., true)]);
    set(&mut e, false);
    shows(&mut e, &[(1.5, true)]);
    // It is still visible, so opening starts nothing, and the next close takes its full time.
    set(&mut e, true);
    assert!(e.quiescent());
    set(&mut e, false);
    shows(&mut e, &[(2.49, true), (2.5, false)]);
}

#[test]
fn keyframes_step_between_the_two_values() {
    let list = keyframed(
        "away 1s linear forwards @keyframes away{0%{visibility:visible}50%{visibility:hidden}100%{visibility:collapse}}",
    )
    .unwrap();
    let css = list.0[0].keyframes.css();
    assert!(css.contains("50%{visibility:hidden;}"), "{css}");
    let mut e = engine("none", true);
    e.set_animations(NODE, &list).unwrap();
    let mut shown = Vec::new();
    for now in [0., 0.49, 0.5, 1., 3.] {
        e.advance(now).unwrap();
        let frame = e.sampled_value(NODE, Property::Visibility).unwrap();
        shown.push(frame.x);
    }
    assert_eq!(shown, [1., 1., 0., 0., 0.]);
    assert!(keyframed("k 1s @keyframes k{to{visibility:none}}").is_err());
}
