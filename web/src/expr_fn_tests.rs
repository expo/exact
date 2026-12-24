use crate::expr_tests::{build, engine, pages};

/// A `fn` whose body maps a list, called with the caller's map index: the
/// body's callback must not take the name the caller's index has.
#[test]
fn a_fn_with_a_map_called_in_a_map_keeps_the_callers_index() {
    let source = r#"fn row(i: number) -> string = range(2).map(c => `${c * 10 + 10 + i}`).join(",")
component App:
  state n = 2
  derive grid = range(n).map((r, i) => row(i)).join("|")
  view:
    text grid testId="grid"
"#;
    let ids = ["grid".to_owned()];
    let [shown] = pages(&[build(source).unwrap()], &ids).try_into().unwrap();
    assert_eq!(shown["grid"], "10,20|11,21");
    assert_eq!(engine(source, &ids), shown);
}

#[test]
fn shared_arithmetic_in_scalar_labels_and_actions() {
    let source = r#"fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
component App:
  state n = 1
  action more:
    n = score(n, 3)
  view:
    column:
      text `${n} ${score(n, 5)} ${score(n, 6)} ${score(n, 7)}` testId="score"
      button "More" press=more
"#;
    assert_eq!(contract::compile(source).unwrap().functions.len(), 1);
    let html = build(source).unwrap();
    let ids = ["score".to_owned()];
    let labels = engine(source, &ids);
    assert_eq!(labels["score"], "1 115 132 149");
    assert!(html.contains(&labels["score"]), "{html}");
    assert!(html.contains("(s0*31)"), "a simple read needs no wrapper");
}

#[test]
fn arithmetic_in_a_callback_binds_the_computed_argument_once() {
    let source = r#"fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
component App:
  state n = 2
  derive label = range(n).map(i => score(i + 1, 5) + score(i, 3) - score(i, 2)).join("|")
  view:
    text label testId="label"
"#;
    let plan = contract::compile(source).unwrap();
    assert_eq!(plan.functions.len(), 1);
    let js = super::expr(&crate::plan::Plan::new(&plan), plan.derives[0].body).unwrap();
    assert_eq!(js.matches("+1)").count(), 1, "{js}");
    let ids = ["label".to_owned()];
    let [shown] = pages(&[build(source).unwrap()], &ids).try_into().unwrap();
    assert_eq!(shown["label"], "132|162", "{shown:?}");
    assert_eq!(engine(source, &ids), shown);
}
