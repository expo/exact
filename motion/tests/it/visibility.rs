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
    assert!(!e.spatial(), "a delayed hide needs no high refresh rate");
    assert_eq!(e.next_change(), Some(0.6), "a delay needs no frames");
    shows(&mut e, &[(0., true), (0.599, true), (0.6, false)]);
    assert!(e.quiescent());
}

#[test]
fn only_the_slide_needs_the_full_refresh_rate() {
    let mut e = engine("translate 300ms, visibility 0s 600ms", true);
    let slide = |x| Change {
        node: NODE,
        property: Property::Translate,
        value: Value::new(x, 0.),
        velocity: None,
    };
    e.observe(slide(0.)).unwrap();
    e.frame();
    set(&mut e, false);
    e.observe(slide(100.)).unwrap();
    assert!(e.spatial());
    shows(&mut e, &[(0.3, true)]);
    assert!(!e.spatial());
    assert_eq!(e.next_change(), Some(0.6));
    shows(&mut e, &[(0.599, true), (0.6, false)]);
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

/// A host sleeps until `next_change`, so the value must not change before it.
#[test]
fn a_held_value_needs_no_frames() {
    let mut e = engine("visibility 1s", false);
    set(&mut e, true);
    e.advance(0.1).unwrap();
    assert_eq!(e.next_change(), Some(1.));

    for timing in [
        "linear",
        "ease-in-out 0.3s reverse",
        "linear alternate",
        "steps(3)",
        "cubic-bezier(0.5, -1, 0.5, 2)",
    ] {
        let list = keyframed(&format!(
            "blink 1s {timing} infinite @keyframes blink{{0%{{visibility:visible}}40%{{visibility:hidden}}60%{{visibility:hidden}}}}"
        ));
        let mut e = engine("none", true);
        e.set_animations(NODE, &list.unwrap()).unwrap();
        e.advance(0.).unwrap();
        assert!(!e.spatial(), "blinking needs no high refresh rate");
        let seen = |e: &Engine| e.sampled_value(NODE, Property::Visibility).unwrap();
        let (mut shown, mut next, mut sleeps) = (seen(&e), e.next_change().unwrap(), 0);
        for ms in 1..4000 {
            let now = f64::from(ms) / 1000.;
            e.advance(now).unwrap();
            // A reversed step comes one instant after its boundary.
            if now + 1e-9 < next {
                assert_eq!(seen(&e), shown, "{timing} at {now}, asleep until {next}");
                sleeps += 1;
            } else {
                (shown, next) = (seen(&e), e.next_change().unwrap());
            }
        }
        let least = if timing.starts_with("cubic") {
            700
        } else {
            3900
        };
        assert!(sleeps > least, "{timing} sleeps through {sleeps} of 4000");
    }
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
