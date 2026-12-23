//! Android `:active` looks: plan selection and the EXPF bytes received by the canvas.

use exact_engine_api::{SafeAreaInsets, Viewport};

const MAGIC: [u8; 4] = 0x4558_5046u32.to_le_bytes();

fn app(active: &str) -> String {
    let rows = active.replace('\n', "\n        ");
    format!(
        "component App:\n  state on = false\n  action flip:\n    on = !on\n  view:\n    button appearance=\"none\" press=flip testId=\"tap\"{rows}\n        text \"Tap\"\n"
    )
}

fn boot(src: &str) -> exact_android::Session {
    exact_android::Session::boot(
        &contract::compile(src).unwrap().encode(),
        1,
        Viewport {
            width: 390.0,
            height: 844.0,
            font: 16.0,
        },
        SafeAreaInsets::default(),
        exact_android::FixedMeasure,
    )
    .unwrap()
}

#[test]
fn a_plain_button_keeps_the_ripple_and_omits_the_press_pass() {
    let uses =
        |src: &str| exact_core_link::plan_uses_press_feedback(&contract::compile(src).unwrap());
    assert!(!uses(&app("")));
    assert!(uses(&app("\n:active:\n  scale=0.85")));
    let delta = boot(&app("")).take_and_acknowledge_delta().unwrap();
    assert!(!delta.windows(4).any(|w| w == MAGIC));

    let stub = include_str!("../app/src/main/java/exact/android/ExactPressFeedbackStub.kt");
    assert!(!stub.contains("HashMap") && !stub.contains("Interpolator"));
    let build_sh = include_str!("../build.sh");
    for part in [
        "--has-press-feedback",
        "--cfg exact_press_feedback",
        "ExactPressFeedbackStub.kt",
        "ExactPressFeedbackStubKt.class",
        "press/ExactPressFeedback.kt",
    ] {
        assert!(build_sh.contains(part), "build.sh lacks {part}");
    }
}

#[cfg(all(exact_native, exact_press_feedback))]
fn rows(delta: &[u8]) -> Option<Vec<[u32; 5]>> {
    let at = delta.windows(4).position(|w| w == MAGIC)? + 4;
    let word = |i: usize| u32::from_le_bytes(delta[at + 4 * i..at + 4 * i + 4].try_into().unwrap());
    Some(
        (0..word(0) as usize)
            .map(|n| std::array::from_fn(|i| word(1 + 5 * n + i)))
            .collect(),
    )
}

#[cfg(all(exact_native, exact_press_feedback))]
#[test]
fn the_tail_carries_scale_opacity_and_background() {
    use exact_scene::motion::press_flag::{HAS_BG, HAS_OPACITY, HAS_SCALE};
    let look = "\n:active:\n  scale=0.85\n  opacity=0.5\n  background-color=\"#ff0000\"";
    let rows = rows(&boot(&app(look)).take_and_acknowledge_delta().unwrap()).expect("EXPF tail");
    let [[_, flags, opacity, scale, background]] = rows[..] else {
        panic!("one button, got {rows:?}");
    };
    let all = HAS_BG | HAS_OPACITY | HAS_SCALE;
    assert_eq!(flags & all, all);
    assert_eq!(f32::from_bits(opacity), 0.5);
    assert_eq!(f32::from_bits(scale), 0.85);
    assert_eq!(background, 0xFFFF_0000);
}

#[cfg(all(exact_native, exact_press_feedback))]
#[test]
fn a_colour_scheme_change_sends_the_other_pressed_background() {
    let look = "\n:active:\n  background-color=\"light-dark(#ff0000, #0000ff)\"";
    let mut session = boot(&app(look));
    let light = rows(&session.take_and_acknowledge_delta().unwrap()).expect("EXPF tail");
    assert_eq!(light[0][4], 0xFFFF_0000);
    session.set_dark(true);
    let dark = rows(&session.take_and_acknowledge_delta().unwrap()).expect("EXPF tail");
    assert_eq!(dark[0][4], 0xFF00_00FF);
}

/// A position-only frame has no room for a tail, so a revision that also changes a pressed look
/// must not travel as one.
#[cfg(all(exact_native, exact_press_feedback))]
#[test]
fn a_look_that_changes_while_boxes_move_still_arrives() {
    let src = "component App:\n  state tick = 0\n  action step:\n    tick = tick + 1\n  task ticker mount:\n    every(8, step)\n  view:\n    column width=300 height=600 position=\"relative\"\n      box position=\"absolute\" left=(tick * 3) top=0 width=16 height=16\n      button appearance=\"none\" press=step testId=\"tap\" width=80 height=40\n        :active:\n          scale=(tick > 2 ? 0.5 : 0.85)\n        text \"Tap\"\n";
    let mut session = boot(src);
    session.set_test_clock_ms(0.0);
    let mut scales = Vec::new();
    let mut packed = 0;
    for _ in 0..6 {
        let delta = session
            .take_and_acknowledge_delta()
            .expect("a delta per tick");
        let due = session.next_deadline().expect("the ticker is armed");
        session.set_test_clock_ms(due.at_ms);
        session.wake_deadline(due.token, due.at_ms as u64);
        packed += usize::from(delta[12] == 2);
        scales.extend(
            rows(&delta)
                .into_iter()
                .flatten()
                .map(|row| f32::from_bits(row[3])),
        );
    }
    assert!(packed > 0, "the moving box must use position-only frames");
    assert_eq!(scales, [0.85, 0.5]);
}
