//! A `translate` with viewport units or a calculation.

fn compiled(attrs: &str) -> Result<Vec<u8>, contract::CompileError> {
    let source = format!(
        "component App:\n  state on = true\n  state n = 5\n  view:\n    box width=100 height=40 {attrs}\n"
    );
    contract::compile(&source).map(|plan| plan.encode())
}

#[test]
fn a_box_moves_by_a_share_of_the_viewport() {
    for value in [
        "0 50vh",
        "-10vw",
        "0 min(50vh, 320px)",
        "calc(100% + 2vmin) 5%",
    ] {
        compiled(&format!("translate=\"{value}\"")).unwrap();
        compiled(&format!("translate=(on ? \"{value}\" : \"0 0\")")).unwrap();
    }
    // The first functions of a `transform` are the properties of their names.
    for (transform, rows) in [
        (
            "translate(calc(50% - 10vw), min(50vh, 320px)) scale(2)",
            "scale=2 translate=\"calc(50% - 10vw) min(50vh, 320px)\"",
        ),
        ("translateY(50vh)", "translate=\"0 50vh\""),
    ] {
        let transform = format!("transform=\"{transform}\"");
        assert_eq!(compiled(&transform).unwrap(), compiled(rows).unwrap());
    }
}

#[test]
fn what_cannot_follow_the_viewport_is_refused_with_its_repair() {
    let before = "put the `translate` property before the list";
    for (attrs, id, repair) in [
        (
            "translate=\"0 calc(1rem + 5px)\"",
            "lower-attr-value",
            "takes px, percentages of the box and viewport lengths",
        ),
        (
            "translate=\"0 5vh 1px\"",
            "lower-attr-value",
            "takes one or two lengths",
        ),
        ("translate=\"0 {n}vh\"", "lower-attr-value", "translate"),
        (
            "transform=\"rotate(3deg) translate(0px, min(5vh, 3px))\"",
            "lower-attr-tag",
            before,
        ),
        // `skewX` keeps the whole list, which holds lengths in pixels.
        (
            "transform=\"translateY(50vh) skewX(5deg)\"",
            "lower-attr-tag",
            before,
        ),
        (
            "gesture=\"pan\" translate=(on ? \"0 5vh\" : \"0 0\")",
            "lower-attr-value",
            "Put `translate` on a box around it",
        ),
    ] {
        let error = compiled(attrs).unwrap_err();
        assert_eq!(error.id, id, "{attrs}: {error:?}");
        assert!(error.message.contains(repair), "{attrs}: {}", error.message);
    }
    for stop in [
        "translate=\"0 50vh\"",
        "transform=\"translateY(min(50vh, 3px))\"",
    ] {
        let source = format!(
            "keyframes rise\n  from {stop}\n  to {}\ncomponent App\n  view\n    box animation=\"rise 1s\"\n",
            if stop.starts_with("transform") { "transform=\"none\"" } else { "translate=\"0 0\"" }
        );
        let error = contract::compile(&source).unwrap_err();
        assert_eq!(error.id, "lower-keyframes", "{error:?}");
        assert!(
            error
                .message
                .ends_with("Use a percentage of the box, or bind a state"),
            "{}",
            error.message
        );
    }
}
