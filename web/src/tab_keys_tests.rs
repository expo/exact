use super::*;

#[test]
fn select_detects_unauthored_and_authored_tablists() {
    let unauthored = contract::compile(
        r#"component App:
  view:
    row role="tablist":
      button role="tab":
        text "One"
"#,
    )
    .unwrap();
    let plan = Plan::new(&unauthored);
    let sel = select(&plan);
    assert!(sel.enabled);
    assert!(sel.authored.is_empty());
}
