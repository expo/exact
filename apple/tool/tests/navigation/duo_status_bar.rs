use super::{check_guide, check_scroll_transitions, duo_presentations, json, Result};

#[test]
#[ignore = "compare Duo Lab status bar changes with the mounted UIKit controller"]
fn toggle_follows_the_controller_guide() -> Result<()> {
    let route = "/safe-areas/status-bar";
    let hide = "Hide the status bar";
    let show = "Show the status bar";
    let steps = [hide, show].map(|button| {
        json!({"press": button, "check-safe-frame": "status-bar-scroll", "wait-for-clock": "yes"})
    });
    let states = duo_presentations("status", route, &steps)?;
    assert_eq!(states.len(), 3);
    check_scroll_transitions(&states);
    for (index, state) in states.iter().enumerate() {
        let hidden = index == 1;
        let button = if hidden { show } else { hide };
        let requested = if hidden { "hidden" } else { "shown" };
        assert_eq!(state["url"], route);
        assert_eq!(state["barsHidden"], hidden, "step {index}");
        assert_eq!(state["hits"][button], button, "step {index}");
        let labels = state["labels"].as_array().unwrap();
        let visible = |text: &str| {
            labels
                .iter()
                .filter(|label| label["shown"] == true && label["text"] == text)
                .count()
        };
        assert_eq!(visible(requested), 1, "step {index}");
        assert_eq!(visible("holds"), 4, "step {index}");
        check_guide(
            index,
            &state["contentScroll"]["frame"],
            &state["stack"]["contentFrame"],
        );
    }
    assert_eq!(
        states[0]["contentScroll"]["frame"],
        states[2]["contentScroll"]["frame"]
    );
    Ok(())
}
