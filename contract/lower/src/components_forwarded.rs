//! Sharing wrappers that forward bare action props (LLP 1243.002).

fn lower(source: &str) -> exact_plan::Plan {
    super::lower_with_census(source, None, crate::ComponentTier::Frames, false).0
}

#[test]
fn wrappers_forward_the_optional_press_event_through_bare_actions() {
    let mut source = r#"component App
  state taps = 0
  action count(event: MouseEvent)
    taps = taps + event.detail
  view
    column
      text `${taps}`
      Card0(go=count)
      Card0(go=count)
"#
    .to_owned();
    for i in 0..8 {
        source += &format!(
            "component Card{i}(go: action)\n  view\n    row\n      Card{}(go=go)\n",
            i + 1
        );
    }
    source += r#"component Card8(go: action)
  view
    button press=go appearance="none"
      text "Count"
"#;
    let plan = lower(&source);
    assert_eq!(plan.component_defs.len(), 9);
    assert_eq!(plan.component_uses.len(), 10);
    assert!(plan.takes_mouse_record());
    let typed = source.replace(": action)", ": action(MouseEvent))");
    assert_eq!(plan, lower(&typed));
}

#[test]
fn a_wrapper_forwarding_a_bare_action_stays_inline_when_the_page_names_its_id() {
    let source = r#"component App
  state taps = 0
  action count(event: MouseEvent)
    taps = taps + event.detail
  view
    column
      column role="region" aria-labelledby="b"
        text `${taps}`
      Wrap(label="a", go=count)
      Wrap(label="b", go=count)
component Wrap(label: string, go: action)
  view
    row id=label
      Leaf(go=go)
component Leaf(go: action)
  view
    button press=go appearance="none"
      text "Count"
"#;
    let plan = lower(source);
    assert!(plan.component_defs.is_empty());
}

#[test]
fn a_forwarding_wrapper_leaves_a_slot_binding_to_expansion() {
    let source = r#"component App
  state taps = 0
  action x(event: MouseEvent)
    taps = taps + event.detail
  view
    Group()
      Wrap(go=x)
      Wrap(go=x)
component Group
  state clicks = 0
  action inner
    clicks = clicks + 1
  slot:
    x = inner
  view
    column
      text `${clicks}`
      children
component Wrap(go: action)
  view
    row
      Leaf(go=go)
component Leaf(go: action)
  view
    button press=go appearance="none"
      text "Count"
"#;
    let plan = lower(source);
    assert!(plan.takes_mouse_record());
    assert!(plan.component_defs.is_empty());
}
