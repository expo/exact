use super::{build, engine};
use exact_motion::math;
use std::io::Write;

const APP: &str = r#"component App:
  state x = 2.5
  derive value = sin(x)
  action flip:
    x = -x
  view:
    column:
      text value.toString() testId="value"
      button "Flip" press=flip
"#;

pub(super) fn source() -> String {
    let mut source = super::row_fixture();
    for (_, of, e) in super::lowered(true) {
        source.push_str(&format!(
            "        text {e} testId=`{}-${{r.id}}`\n",
            of.name()
        ));
    }
    source
}

pub(super) fn cases() -> serde_json::Value {
    let source = source();
    let mut ids = Vec::new();
    for row in super::rows().as_array().unwrap() {
        for (_, of, _) in super::lowered(true) {
            ids.push(format!("{}-{}", of.name(), row["id"].as_str().unwrap()));
        }
    }
    serde_json::json!({"html": build(&source).unwrap(), "ids": ids, "engine": engine(&source, &ids)})
}

#[test]
fn only_live_calls_select_their_helpers() {
    for (call, sin, cos) in [
        ("floor(x)", false, false),
        ("sqrt(x)", false, false),
        ("sin(x)", true, false),
        ("cos(x)", false, true),
        ("sin(x) + cos(x)", true, true),
    ] {
        let html = build(&APP.replace("sin(x)", call)).unwrap();
        assert_eq!(html.matches("function $sin(").count(), usize::from(sin));
        assert_eq!(html.matches("function $cos(").count(), usize::from(cos));
        assert_eq!(
            html.matches("const $trig=").count(),
            usize::from(sin || cos)
        );
        assert_eq!(html.contains("Math.sqrt("), call == "sqrt(x)");
    }
}

fn compare(count: usize) {
    let source = APP
        .replace("  view:", "  action invalid:\n    x = sqrt(-x)\n  view:")
        .replace(
            "      button",
            "      text `${cos(x)} ${sqrt(x)}`\n      button",
        )
        + "      button \"Invalid\" press=invalid\n";
    let html = build(&source).unwrap();
    let expected = &engine(&source, &["value".into()])["value"];
    assert!(html.contains(&format!(">{expected}<")));
    let mut rows = Vec::new();
    let mut emit = |x: f64| {
        for n in [x, math::sin(x), math::cos(x), math::sqrt(x)] {
            rows.extend_from_slice(&n.to_le_bytes());
        }
    };
    let mut seed = 0x9E3779B97F4A7C15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for i in 0..count {
        let (a, b) = (next(), next());
        let u = (a >> 11) as f64 / (1u64 << 53) as f64;
        emit(match i % 6 {
            0 => f64::from_bits(a),
            1 => (u - 0.5) * 20.,
            2 => (u - 0.5) * 1500.,
            3 => {
                (a % 2000) as f64 * std::f64::consts::FRAC_PI_4 * if b & 1 == 0 { 1. } else { -1. }
            }
            4 => u,
            _ => (u - 0.5) * 2f64.powi((b % 80) as i32),
        });
    }
    let edges = [
        0.,
        -0.,
        1.,
        -1.,
        0.5,
        2.,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::MIN_POSITIVE,
        5e-324,
        f64::MAX,
        709.782712893384,
        709.79,
        -745.2,
        -745.13,
        -708.4,
        -720.,
        1e300,
        1e22,
        2.5,
    ];
    // The binary64 sample pairs every edge with every other. Unary calls use x.
    for x in edges {
        for _ in edges {
            emit(x);
        }
    }
    let mut child = std::process::Command::new("bun")
        .args(["tests/support/math.mjs", &html, expected])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&rows).unwrap();
    assert!(child.wait().unwrap().success());
}

#[test]
fn published_math_matches_the_runner_in_chromium() {
    compare(3000);
}

#[test]
#[ignore = "hourly comparison over the full binary64 sample"]
fn published_math_full_sample() {
    compare(600_000);
}
