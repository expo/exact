//! Changes that Windows can show immediately (LLP 1271.005 D5).
use super::{admit, plan, refused, view, App, Runner};

#[test]
fn a_transition_of_none_needs_no_player() {
    for body in [
        "column transition=\"none\"",
        "button \"a\" transition=\"none\"",
    ] {
        assert_eq!(refused(&view(body)), "", "{body}");
    }
    let chosen = |other: &str| {
        refused(&plan(&format!(
            "component App:\n  state on = true\n  view:\n    column transition=(on ? \"none\" : \"{other}\")\n"
        )))
    };
    assert_eq!(chosen("none"), "");
    assert!(chosen("opacity 1s").contains("`transition` only as a literal `none`"));
}

#[test]
fn a_scaled_box_holds_only_what_the_page_draws_itself() {
    let scaled = view("row scale=\"2 1\"");
    assert_eq!(admit(&scaled, &App::default()).unwrap(), Runner::Standard);
    let inside = |body: &str| refused(&view(&format!("row scale=2:\n        {body}")));
    for body in [
        "text \"a\"",
        "button \"a\"",
        "input type=\"checkbox\" aria-label=\"a\"",
        "column position=\"absolute\" top=4",
        "dialog id=\"d\":\n          input aria-label=\"a\"",
    ] {
        assert_eq!(inside(body), "", "{body}");
    }
    for body in [
        "input aria-label=\"a\"",
        "input type=\"range\" aria-label=\"a\" min=0 max=9 value=1",
        "column:\n          scroll height=20:\n            text \"a\"",
        "iframe src=\"https://example.com/\" title=\"a\"",
        "column position=\"sticky\" top=0",
        "column position=\"fixed\" top=0",
        "dialog id=\"d\" scale=2:\n          text \"a\"",
    ] {
        assert!(inside(body).contains("does not scale"), "{body}");
    }
    let own = refused(&view("scroll height=20 scale=2:\n        text \"a\""));
    assert!(own.contains("does not scale"), "{own}");
    // The box itself plays nothing.
    let played = refused(&plan(
        "keyframes grow\n  from scale=\"0 1\"\n  to scale=\"1 1\"\n\ncomponent App:\n  view:\n    column animation=\"grow 1s linear\"\n",
    ));
    assert!(played.contains("`animation`"), "{played}");
}

#[test]
fn a_dialog_shields_only_the_call_inside_it() {
    let dialog = "dialog id=\"d\":\n        Field()";
    let row = "row scale=2:\n        Field()";
    for (a, b) in [(dialog, row), (row, dialog)] {
        let page = plan(&format!(
            r#"component App:
  view:
    column:
      {a}
      {b}
component Field():
  view:
    column:
      input aria-label="Name"
"#
        ));
        assert_eq!(page.component_uses.len(), 2);
        assert!(refused(&page).contains("does not scale"), "{a} then {b}");
    }
}

#[test]
fn resting_transforms_use_the_painted_layer() {
    for body in [
        r#"box width=200 height=80 background-color="red" transform="skewX(-3deg) scaleY(1.06)" transform-origin="50% 0""#,
        r#"text "Photo" rotate=5"#,
        r#"box translate="50% 2px""#,
    ] {
        assert_eq!(
            admit(&view(body), &App::default()).unwrap(),
            Runner::Standard
        );
    }
    for (style, child, name) in [
        ("rotate=5", r#"input aria-label="Name""#, "text field"),
        (
            r#"translate="5px""#,
            r#"iframe src="https://example.com/" title="a""#,
            "iframe",
        ),
        (
            r#"transform="skewX(5deg)""#,
            "scroll height=20:\n          text \"a\"",
            "scroll",
        ),
    ] {
        let why = refused(&view(&format!("row {style}:\n        {child}")));
        assert!(why.contains(name) && why.contains("Move"), "{why}");
    }
}

#[test]
fn a_computed_translation_cannot_hide_a_depth() {
    let check = |value: &str| {
        let page = plan(&format!(
            r#"component App:
  state shift = "0px"
  state z = 3
  action moveBox:
    shift = "1px 2px 3px"
  view:
    button "Move" translate={value} press=moveBox
"#
        ));
        refused(&page)
    };
    assert_eq!(check(r#"(z == 3 ? "12px 0" : "0 0")"#), "");
    let reasons = ["shift", "`0px 0px ${z}px`"].map(check);
    assert!(
        reasons.iter().all(|why| why.contains("third length")),
        "{reasons:?}"
    );
}

#[test]
fn a_saved_percentage_translation_also_moves_its_children() {
    use exact_core_plan::BindingKey;
    use exact_schema::StyleId;
    let mut page = plan(
        "component App:\n  view:\n    box translate=\"50%\":\n      input aria-label=\"Name\"\n",
    );
    let percent = page
        .bindings
        .iter()
        .position(|b| b.is_style(StyleId::TranslatePercent))
        .unwrap();
    let bindings = &mut page.nodes.to_mut()[0].bindings;
    bindings.start = percent as u32;
    bindings.len = 1;
    let why = refused(&page);
    assert!(why.contains("text field"), "{why}");
}

#[test]
fn windows_explains_unreadable_transform_values_at_the_binding() {
    let check = |style| {
        let page = plan(&format!(
            r#"component App:
  state angle = "x 45deg"
  state point = "50% 0"
  state degrees = 45
  view:
    box {style}
"#
        ));
        admit(&page, &App::default()).err().unwrap_or_default()
    };
    assert!(check("rotate=degrees").is_empty());
    let failures = [
        ("rotate=angle", "5deg"),
        ("rotate=`x ${degrees}deg`", "5deg"),
        ("transform-origin=point", "50% 0"),
    ]
    .map(|(style, fix)| (check(style), fix));
    assert!(
        failures.iter().all(
            |(errors, fix)| errors.iter().any(|e| e.message.contains(fix)
                && matches!(
                    e.sites.as_slice(),
                    [exact_core_plan::AdmissionSite::NodeBinding(..)]
                ))
        ),
        "{failures:?}"
    );
}

#[test]
fn move_a_dialog_transform_inside() {
    let why = refused(&view("dialog id=\"d\" rotate=5:\n        text \"a\""));
    assert!(why.contains("inside the `dialog`"), "{why}");
}

#[test]
fn a_paragraph_moves_as_a_whole() {
    for style in ["rotate=45", "scale=2", r#"translate="4px""#] {
        let why = refused(&view(&format!("text:\n        text \"Link\" {style}")));
        assert!(why.contains("box around the paragraph"), "{style}: {why}");
    }
}

#[test]
fn every_origin_in_a_saved_choice_must_parse() {
    let mut p=plan("component App:\n  state on = true\n  view:\n    box rotate=30 transform-origin=(on ? \"50% 0\" : \"10% 0\")\n");
    assert_eq!(refused(&p), "");
    let i = p.strings.iter().position(|s| s == "10% 0").unwrap();
    p.strings.set(i, "0 0 5px");
    assert!(refused(&p).contains("transform-origin"));
}
