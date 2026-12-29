use super::*;

#[test]
fn open_styles_search_the_strings_once() {
    let plan = contract::compile(
        r#"component App:
  state space = 1
  view:
    text "Probe" padding=(space+1)
"#,
    )
    .unwrap();
    let visits = core::cell::Cell::new(0);
    let test = word_test(&plan, |word| {
        visits.set(visits.get() + usize::from(word == "Probe"));
        false
    });
    let styles = plan
        .bindings
        .iter()
        .filter(|b| b.kind == BindingKind::Style);
    let open = styles.filter(|b| {
        assert!(!test(b));
        crate::binding_closed_values(&plan, b, |_| Some(())).is_none()
    });
    assert_eq!(open.count(), 4, "one for each side");
    assert_eq!(visits.get(), 1);
}
