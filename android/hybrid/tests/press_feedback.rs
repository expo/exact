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
