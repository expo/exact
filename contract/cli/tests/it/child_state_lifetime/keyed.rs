//! A child that its call gives a `key`.
use super::*;

const KEYED_CARD: &str = r#"component App:
  state selected = 1
  state title = "first"
  action edit:
    title = "second"
  action select(n: number):
    selected = n
  view:
    column:
      Card(key=title) key=selected

component Card(key: string):
  state initial = key
  view:
    column:
      text `${initial} ${key}` testId="card"
      Count()

component Count:
  state n = 0
  action add:
    n = n + 1
  view:
    column:
      button "Add" press=add testId="add"
      text n.toString() testId="count"
"#;

#[test]
fn a_component_key_owns_the_child_and_its_descendants() {
    for key in ["selected", "selected.toString()", "selected == 1"] {
        let src = KEYED_CARD.replace("key=selected", &format!("key={key}"));
        let plan = contract::compile(&src).unwrap();
        assert_eq!(plan.component_def_frames.len(), 2);
        assert!(plan.timers.is_empty());
        let mut host = exact_core_link::dynamic(exact_core_plan::StyleColumn::Web);
        host.property_mask &= !exact_core_plan::TIMERS;
        assert!(host.admit(&plan).unwrap().missing.is_empty());
        let mut r = boot_plan(plan);
        press(&mut r, "add").unwrap();
        r.act("edit", vec![]).unwrap();
        assert_eq!(text(&r, "card"), "first second");
        assert_eq!(text(&r, "count"), "1");
        for next in [2., 1.] {
            r.act("select", vec![Value::Number(next)]).unwrap();
            assert_eq!(text(&r, "card"), "second second");
            assert_eq!(text(&r, "count"), "0");
            press(&mut r, "add").unwrap();
        }
    }
}

#[test]
fn an_unused_keyed_call_keeps_the_only_live_call_inline() {
    let plain = KEYED_CARD.replace(" key=selected", "");
    let unused = format!("{plain}\ncomponent Unused:\n  view:\n    Card(key=\"unused\") key=1\n");
    let plan = contract::compile(&unused).unwrap();
    assert!(plan.component_defs.is_empty());
    assert!(plan.encode() == contract::compile(&plain).unwrap().encode());
}

#[test]
fn a_component_key_checks_the_same_values_as_a_row_key() {
    let bad = KEYED_CARD.replace("key=selected", "key=[selected]");
    assert_eq!(contract::compile(&bad).unwrap_err().id, "type-each-key");
    let mut r = boot(&KEYED_CARD.replace("key=selected", "key=1 / selected"));
    press(&mut r, "add").unwrap();
    let err = r.act("select", vec![Value::Number(0.)]).unwrap_err();
    assert!(err.contains("NonFiniteKey"), "{err}");
    assert_eq!(text(&r, "count"), "1");
}

#[test]
fn a_component_key_needs_a_frame_and_preserves_a_key_prop() {
    let formatted = contract_syntax::fmt::format_canonical(KEYED_CARD).unwrap();
    assert!(
        formatted.contains("Card(key=title) key=selected"),
        "{formatted}"
    );
    let root = KEYED_CARD.replace("    column:\n      Card(", "    Card(");
    let err = contract::compile(&root).unwrap_err();
    assert_eq!(err.id, "lower-root-region");
    assert!(err.message.contains("key="), "{err}");
    let unsupported = KEYED_CARD.replace("column:\n      text `", "scroll:\n      text `");
    for err in [
        contract::compile_inline(KEYED_CARD).unwrap_err(),
        contract::compile(&unsupported).unwrap_err(),
    ] {
        assert_eq!(err.id, "lower-component-key", "{err}");
        assert!(err.message.contains("key="), "{err}");
        assert!(err.message.contains("parent"), "{err}");
        assert!(err.message.contains("for "), "{err}");
    }
}

#[test]
fn a_refused_keyed_child_names_the_call_key() {
    for (parent, id) in [
        ("column a11y-merge=true", "lower-a11y-merge-dynamic-list"),
        (
            r#"button appearance="auto" press=edit"#,
            "lower-button-style-attr",
        ),
    ] {
        let src = KEYED_CARD.replace(
            "    column:\n      Card",
            &format!("    {parent}:\n      Card"),
        );
        let error = contract::compile(&src).unwrap_err();
        assert_eq!(error.id, id, "{error}");
        assert!(error.message.contains("key="), "{error}");
    }
}

#[test]
fn a_child_with_a_request_starts_again_in_a_keyed_row() {
    let page = r#"type P = { n: number }
component App:
  state selected = 0
  action select(n: number):
    selected = n
  view:
    column:
      if selected != 0:
        Card(id=selected)
component Card(id: number):
  resource rows = wait(id) as shape P[]
  state n = id * 10
  action add:
    n = n + 1
  view:
    column:
      text `${rows.length}` testId="rows"
      text `${n}` press=add testId="draft" role="button"
"#;
    let call = "      if selected != 0:\n        Card(id=selected)\n";
    let row = "      for id in (selected == 0 ? [] : [selected]) key=id:\n        Card(id=id)\n";
    for (source, shown) in [
        (page.to_string(), ["10", "11", "", "30"]),
        (page.replace(call, row), ["10", "20", "", "30"]),
    ] {
        let mut r = boot(&source);
        for (id, expected) in [1., 2., 0., 3.].into_iter().zip(shown) {
            r.act("select", vec![Value::Number(id)]).unwrap();
            assert_eq!(texts(&r, "draft").concat(), expected, "{id} in {source}");
            for request in r.take_requests() {
                let reply = Outcome::Response(Response {
                    status: 200,
                    headers: vec![],
                    body: vec![],
                });
                r.fulfill(request.ticket, reply).unwrap();
            }
            if id != 0. {
                assert_eq!(text(&r, "rows"), "3");
                press(&mut r, "draft").unwrap();
            }
        }
    }
    let keyed = page.replace("Card(id=selected)", "Card(id=selected) key=selected");
    let error = contract::compile(&keyed).unwrap_err();
    assert_eq!(error.id, "syntax-child-request-place");
    for part in [
        "keeps its state",
        "outside any `if`",
        "`for id in [selected] key=id:`",
    ] {
        assert!(error.message.contains(part), "{error}");
    }
}
