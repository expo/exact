//! Which elements can give a screen reader a value (LLP 1172.001).

#[test]
fn only_a_spinbutton_that_takes_the_arrow_keys_has_a_value() {
    let check = |element: &str| {
        let plan = contract::compile(&format!(
            "component App:\n  state n = 1\n  action adjust(key: string):\n    n = n + 1\n  view:\n    {element} aria-label=\"Boxes\" aria-valuenow=n aria-valuemin=0 aria-valuemax=9 aria-valuetext=`${{n}} boxes`:\n      text \"Boxes\"\n"
        ))
        .unwrap();
        let root = tempfile::tempdir().unwrap();
        let checked = exact_linux_api::describe(root.path(), &plan, false);
        checked.map(drop).map_err(|e| e.to_string())
    };
    check(r#"row role="spinbutton" tabindex=0 keydown=adjust"#).unwrap();
    for element in [
        r#"row role="spinbutton" tabindex=0"#,
        r#"row role="slider" tabindex=0 keydown=adjust"#,
    ] {
        let refusal = check(element).unwrap_err();
        for name in ["now", "min", "max", "text"] {
            let says = format!("Linux gives a screen reader `aria-value{name}` only");
            assert!(refusal.contains(&says), "{element}: {refusal}");
        }
    }
}
