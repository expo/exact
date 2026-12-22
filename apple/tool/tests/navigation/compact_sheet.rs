use super::{matches_guide, Frame};
use serde_json::Value;

fn attached(window: Frame, safe: Frame, page: Frame) -> bool {
    let bottom = window[1] + window[3];
    page[1] <= safe[1] + 0.5 && matches_guide([[safe[0], page[1], safe[2], bottom - page[1]], page])
}

#[test]
fn compact_attachment_requires_safe_width_and_the_window_bottom() {
    let window = [0., 0., 874., 402.];
    let safe = [62., 0., 750., 382.];
    assert!(attached(window, safe, [62., -2., 750., 404.]));
    assert!(!attached(window, safe, window));
    assert!(!attached(window, safe, safe));
    assert!(!attached(window, safe, [62., 201., 750., 201.]));
    assert!(!attached(window, safe, [124., -2., 626., 404.]));
}

pub(super) fn check_medium(states: &[Value]) {
    let [opening, opened, landscape, large, medium, portrait, expanded, restored] = states else {
        panic!("expected two portrait observations and three stops in each orientation");
    };
    let frame = |s: &Value, key: &str| -> Frame { serde_json::from_value(s[key].clone()).unwrap() };
    let page = |s: &Value| frame(s, "sheetFrame");
    assert!(opened["sheetIdentity"].is_string());
    for s in states {
        assert_eq!(s["sheetIdentity"], opened["sheetIdentity"]);
        assert_eq!(s["hits"]["Done"], "Done");
        let labels = s["labels"].as_array().unwrap();
        for edge in ["left", "right", "top", "bottom"] {
            let id = format!("sheet-detents-medium-root-{edge}-verdict");
            assert!(
                labels
                    .iter()
                    .any(|l| l["testId"] == id && l["text"] == "holds"),
                "{id}"
            );
        }
    }
    for (requested, group) in [
        (
            "medium",
            &[opening, opened, landscape, medium, portrait, restored][..],
        ),
        ("large", &[large, expanded][..]),
    ] {
        for s in group {
            assert!(s["labels"].as_array().unwrap().iter().any(|label| {
                label["testId"] == "sheet-detents-medium-selected" && label["text"] == requested
            }));
        }
    }
    for s in [landscape, large, medium] {
        assert_eq!(s["compactHeight"], true);
        let window = frame(s, "windowBounds");
        let safe = frame(s, "windowGuide");
        assert!(window[2] > window[3] && safe[2] < window[2]);
        assert!(
            attached(window, safe, page(s)),
            "{window:?} {safe:?} {:?}",
            page(s)
        );
        assert!(matches_guide([page(large), page(s)]));
    }
    // Medium is inactive in compact height. The same request takes effect on return.
    for s in [opening, opened, portrait, expanded, restored] {
        assert_eq!(s["compactHeight"], false);
        let bounds = frame(s, "windowBounds");
        assert!(bounds[3] > bounds[2]);
    }
    assert!(page(expanded)[3] > page(opened)[3] + 100.);
    assert!(matches_guide([page(opened), page(portrait)]));
    assert!(matches_guide([page(opened), page(restored)]));
}
