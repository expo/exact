//! Android `progressive-blur`: plan selection and the EXBB bytes received by the canvas.

use exact_engine_api::{SafeAreaInsets, Viewport};

const MAGIC: [u8; 4] = 0x4558_4242u32.to_le_bytes();

fn viewport() -> Viewport {
    Viewport {
        width: 390.0,
        height: 844.0,
        font: 16.0,
    }
}

fn blur_app(radius: &str) -> String {
    format!(
        "component App:\n  view:\n    view width=200 height=80 backgroundMaterial=\"progressive-blur\"{radius}\n"
    )
}

fn boot(src: &str) -> Result<exact_android::Session, String> {
    let plan = contract::compile(src).unwrap();
    exact_android::Session::boot(
        &plan.encode(),
        1,
        viewport(),
        SafeAreaInsets::default(),
        exact_android::FixedMeasure,
    )
    .map_err(|e| e.to_string())
}

#[test]
fn a_plain_app_omits_the_backdrop_pass() {
    let plain = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
    assert!(!exact_core_link::plan_uses_progressive_blur(&plain));
    let glass = contract::compile(
        "component App:\n  view:\n    view width=10 height=10 backgroundMaterial=\"glass\"\n",
    )
    .unwrap();
    assert!(!exact_core_link::plan_uses_progressive_blur(&glass));
    assert!(exact_core_link::plan_uses_progressive_blur(
        &contract::compile(&blur_app("")).unwrap()
    ));
    let delta = boot("component App:\n  view:\n    text \"Hello\"\n")
        .unwrap()
        .take_and_acknowledge_delta()
        .expect("initial delta");
    assert!(!delta.windows(4).any(|w| w == MAGIC));

    let stub = include_str!("../app/src/main/java/exact/android/ExactBackdropBlurStub.kt");
    assert!(!stub.contains("RenderNode") && !stub.contains("RenderEffect"));
    let build_sh = include_str!("../build.sh");
    assert!(build_sh.contains("--has-backdrop-blur"));
    assert!(build_sh.contains("--cfg exact_backdrop_blur"));
    assert!(build_sh.contains("ExactBackdropBlurStubKt.class"));
    assert!(build_sh.contains("backdrop/ExactBackdropBlur.kt"));
}

#[cfg(not(all(exact_native, exact_backdrop_blur)))]
#[test]
fn progressive_blur_fails_closed_without_the_cfg() {
    let err = boot(&blur_app("")).err().expect("boot must refuse");
    assert!(err.contains("exact_backdrop_blur"), "got: {err}");
}

#[cfg(all(exact_native, exact_backdrop_blur))]
fn tail(delta: &[u8]) -> Vec<(u32, f32)> {
    let at = delta
        .windows(4)
        .position(|w| w == MAGIC)
        .expect("EXBB tail emitted");
    let word = |i: usize| <[u8; 4]>::try_from(&delta[at + 4 + 4 * i..at + 8 + 4 * i]).unwrap();
    let count = u32::from_le_bytes(word(0)) as usize;
    (0..count)
        .map(|n| {
            let id = u32::from_le_bytes(word(1 + 2 * n));
            (id, f32::from_le_bytes(word(2 + 2 * n)))
        })
        .collect()
}

#[cfg(all(exact_native, exact_backdrop_blur))]
#[test]
fn the_tail_carries_each_box_and_its_radius() {
    for (attr, radius) in [(" progressiveBlurRadius=24", 24.0), ("", 16.0)] {
        let mut session = boot(&blur_app(attr)).unwrap();
        let rows = tail(&session.take_and_acknowledge_delta().expect("initial delta"));
        assert_eq!(rows.len(), 1, "{attr}");
        assert_eq!(rows[0].1, radius, "{attr}");
    }
}

#[cfg(all(exact_native, exact_backdrop_blur))]
#[test]
fn a_radius_of_zero_or_less_draws_no_blur() {
    for attr in [" progressiveBlurRadius=0", " progressiveBlurRadius=-4"] {
        let mut session = boot(&blur_app(attr)).unwrap();
        let delta = session.take_and_acknowledge_delta().expect("initial delta");
        assert!(!delta.windows(4).any(|w| w == MAGIC), "{attr}");
    }
}
