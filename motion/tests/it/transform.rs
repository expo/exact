//! `transform` in keyframes against the matrices Chrome computes.

use exact_motion::{Animation, Direction, Easing, FillMode, Keyframes};
use exact_svg_parse::TransformList;

/// One row per sample: the progress before easing, `getComputedStyle`'s
/// matrix and the keyframes, under `1s ease-out both`. The browser test in
/// `web/tests/keyframes-browser.test.mjs` measures the same rows again.
const CHROME: &str = include_str!("../fixtures/transform-chrome.tsv");

fn awning(body: &str) -> Animation {
    Animation {
        name: "k".into(),
        duration: 1.0,
        easing: Easing::EaseOut,
        fill: FillMode::Both,
        direction: Direction::Normal,
        keyframes: Keyframes::parse(body).unwrap(),
        ..Animation::default()
    }
}

/// The largest difference from Chrome over every row, once `edit` has changed
/// each list that the engine samples.
fn error(edit: impl Fn(&mut TransformList)) -> f64 {
    let mut worst = 0.0f64;
    for row in CHROME.lines() {
        let [at, matrix, body] = row.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{row}")
        };
        let mut list = awning(body)
            .transform(at.parse().unwrap(), &TransformList::default())
            .unwrap();
        edit(&mut list);
        for (ours, chrome) in list.matrix().iter().zip(matrix.split(' ')) {
            worst = worst.max((f64::from(*ours) - chrome.parse::<f64>().unwrap()).abs());
        }
    }
    worst
}

#[test]
fn a_sampled_transform_is_chromes_matrix() {
    // Chrome prints six significant digits of values up to 41.
    let worst = error(|_| {});
    assert!(worst < 1e-3, "{worst}");
    // Seed: the functions applied in the reverse order.
    let seeded = error(|list| list.0.reverse());
    assert!(seeded > 1e-2, "{seeded}");
}

#[test]
fn stops_name_the_same_functions_or_none() {
    let rule =
        |to: &str| Keyframes::parse(&format!("0%{{transform:skewX(5deg)}}to{{transform:{to}}}"));
    for same in ["none", "skewX(0deg)"] {
        rule(same).unwrap();
    }
    for other in [
        "skewY(0deg)",
        "skew(1deg)",
        "scale(1)",
        "skewX(1deg) scale(1)",
    ] {
        let error = rule(other).unwrap_err().to_string();
        assert!(
            error.contains("the same functions in the same order"),
            "{other}: {error}"
        );
    }
    assert!(rule("skewX(1e39deg)").is_err());
}

#[test]
fn a_later_transform_at_one_offset_wins_and_prints_once() {
    let css = Keyframes::parse("50%{transform:skewX(5deg);opacity:0}50%{transform:skewX(9deg)}")
        .unwrap()
        .css();
    assert_eq!(css, "50%{opacity:0;transform:skewX(9deg);}");
}
