#[test]
fn grouped_button_with_bound_disabled_links_both_ink_choices_on_ios() {
    let plan = contract::compile(
        r#"component App
  state busy = true
  action toggle
    busy = !busy
  view
    list listStyle="inset-grouped" flex=1
      section
        button "Continue" press=toggle disabled=busy
        button press=toggle disabled=busy
          image "symbol:sf/star"
          text "Star"
        button "Toggle" press=toggle
"#,
    )
    .unwrap();
    exact_core_link::admit_ios(&plan, false).unwrap();
    exact_core_link::emit_uikit(&plan, false, true, true, true).unwrap();
}
