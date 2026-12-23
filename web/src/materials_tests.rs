//! `backgroundMaterial` values that the browser leaves out, literal and live.

fn app(material: &str) -> String {
    format!(
        "component App\n  state on = false\n  action flip\n    on = !on\n  view\n    column\n      button \"Flip\" press=flip\n      row testId=\"bar\" {material}\n        text \"Bar\"\n"
    )
}

#[test]
fn progressive_blur_publishes_as_an_ordinary_box() {
    for material in [
        "backgroundMaterial=\"progressive-blur\"",
        "backgroundMaterial=\"progressive-blur\" progressiveBlurRadius=24",
        "backgroundMaterial=(on ? \"progressive-blur\" : \"none\")",
        "backgroundMaterial=(on ? \"progressive-blur\" : \"glass\") progressiveBlurRadius=24",
        "backgroundMaterial=\"progressive-blur\" progressiveBlurRadius=(on ? 24 : 0)",
    ] {
        let html = crate::expr_tests::build(&app(material))
            .unwrap_or_else(|e| panic!("{material}: {e:?}"));
        assert!(!html.contains("progressive-blur"), "{material}: {html}");
    }
}

#[test]
fn a_live_material_the_browser_cannot_leave_out_is_still_refused() {
    let live = app("backgroundMaterial=(on ? \"progressive-blur\" : \"thin\")");
    assert!(crate::expr_tests::build(&live).is_err());
}
