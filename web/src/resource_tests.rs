mod sources_tests {
    use crate as exact_static_web;
    include!("../tests/sources.rs");
}

mod requests_tests {
    use crate as exact_static_web;
    include!("../tests/sources-requests.rs");
}

mod status_tests {
    use crate as exact_static_web;
    include!("../tests/sources-status.rs");
}

mod item_tests {
    use crate as exact_static_web;
    include!("../tests/source_state.rs");
}

#[test]
fn empty_dynamic_binding_skips_cache_and_work_counter() {
    let compiled =
        contract::compile("component App:\n  state label = \"a\"\n  view:\n    text label\n")
            .unwrap();
    let plan = super::Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    let mut census = crate::census::Census::default();
    census.development = true;
    let value = crate::bindings::value(
        &plan,
        plan.bindings.iter().next().unwrap().expr,
        &super::Scope::default(),
        exact_plan::BindingsId(0),
        String::new(),
        &mut census,
    )
    .unwrap();
    assert_eq!(value, "");
}

#[test]
fn empty_conditional_arms_leave_no_rows() {
    use super::*;
    let compiled = contract::compile("component App:\n  view:\n    text \"a\"\n").unwrap();
    let plan = Plan::new(&compiled);
    let scope = Scope::default();
    let mut census = Census::default();
    census.development = true;
    for kind in [exact_plan::RegionKind::When, exact_plan::RegionKind::Match] {
        let row = view_arms::emit(
            &plan,
            &mut census,
            &scope,
            0,
            kind,
            "subject",
            |_| unreachable!(),
            "v",
            None,
            &[(Some("[]".into()), scope.clone()), (None, scope.clone())],
            None,
        )
        .unwrap();
        let view = View {
            plan: &plan,
            parent: None,
            arm: None,
            scope: &scope,
            split: false,
        };
        assert_eq!(
            finish(view, &mut census, vec![(0, row)], false).unwrap(),
            "[]"
        );
    }
}

fn publish_with_fields(count: usize, source: &str) -> String {
    let mut fields = String::new();
    let mut labels = String::new();
    for i in 0..count {
        fields.push_str(&format!("  state value{i} = {i}\n"));
        labels.push_str(&format!("      text value{i}.toString()\n"));
    }
    let source = source
        .replace("component App:\n", &format!("component App:\n{fields}"))
        .replacen("    column:\n", &format!("    column:\n{labels}"), 1);
    crate::expr_tests::build(&source).unwrap()
}

#[test]
fn a_wide_view_initializes_a_row_without_reading_the_whole_session() {
    let source = r#"component App:
  view:
    column:
      for item in [1, 2] key=item:
        Counter()
component Counter:
  state count = 7
  action increment:
    count = count + 1
  view:
    button count.toString() press=increment
"#;
    // The row's own field counts towards the 512 reached slots.
    let wide = publish_with_fields(511, source);
    assert!(wide.contains("routeLocal(511,k,()=>s511)"));
    assert!(wide.contains("init?init():read()[slot]"));
    let narrow = publish_with_fields(510, source);
    assert!(narrow.contains("function routeLocal(slot,key){"));
}

#[test]
fn a_wide_view_with_only_root_fields_needs_no_local_runtime() {
    let html = publish_with_fields(
        512,
        r#"component App:
  action increment:
    value0 = value0 + 1
  view:
    column:
      for item in [1, 2] key=item:
        button `${item}:${value0}` press=increment
"#,
    );
    assert!(html.contains("scopeNew()"));
    assert!(!html.contains("function routeLocal("));
}

#[test]
fn a_wide_view_with_only_a_conditional_mutation_needs_no_initializer() {
    let html = publish_with_fields(
        512,
        r#"source keep(id: number) -> number:
  method "POST"
  url "https://example.test/keep/{id}"
component App:
  state open = false
  action toggle:
    open = !open
  view:
    column:
      button "Show" press=toggle
      if open:
        Editor()
component Editor:
  mutation saved as shape number
  action save:
    send saved = keep(1)
  view:
    column:
      button "Send" press=save
      text `${pending(saved)}`
"#,
    );
    assert!(html.contains("function routeLocal(slot,key){"));
}

#[test]
fn flat_buttons_share_the_event_names_and_keep_their_own_actions() {
    let mut source = String::from(
        r#"component App:
  state choice = ""
  action choose(id: string):
    choice = id
  view:
    column:
      for i in range(1) key=i:
        text choice
"#,
    );
    source.push_str("      button \"Once\" blur=choose(\"leave\") press=choose(\"once\")\n");
    for i in 0..256 {
        source.push_str(&format!(
            "      button \"Pick {i}\" focus=choose(\"focus{i}\") press=choose(\"pick{i}\")\n"
        ));
    }
    let html = crate::expr_tests::build(&source).unwrap();
    assert!(!html.contains(r#"return {press,event:["blur"]"#));
    for event in ["focus", "click"] {
        assert_eq!(html.matches(&format!("event:[\"{event}\"")).count(), 1);
    }
    for i in 0..256 {
        assert!(html.contains(&format!("\"focus{i}\"")));
        assert!(html.contains(&format!("\"pick{i}\"")));
    }
    let refused = source.replace(
        "  view:",
        "  action heard(within: bool):\n    choice = within ? \"yes\" : \"no\"\n  view:",
    )
        + "      button \"Last\" press=choose(\"last\") accessibilityfocuschange=heard\n";
    let reason = crate::expr_tests::build(&refused).unwrap_err();
    assert!(reason.contains("screen reader focus"), "{reason}");
}

#[test]
fn listeners_that_read_within_do_not_pay_for_a_shared_record() {
    let mut source = String::from(
        r#"component App:
  state choice = ""
  action choose(id: string):
    choice = id
  action left(e: FocusEvent):
    if !e.within:
      choice = ""
  view:
    column:
      for i in range(1) key=i:
        text choice
      column focusin=choose("in") focusout=choose("out"):
        text "Plain"
"#,
    );
    for i in 0..12 {
        source.push_str(&format!("      Panel(label=\"Panel {i}\")\n"));
    }
    for i in 0..4 {
        source.push_str(&format!(
            "      column focusin=left focusout=left:\n        button \"Pick {i}\" focusout=left press=choose(\"{i}\")\n"
        ));
    }
    for i in 0..48 {
        source.push_str(&format!("      text \"Line {i}\"\n"));
    }
    source.push_str(
        r#"component Panel:
  props:
    label: string
  state open = false
  action go:
    open = !open
  view:
    column:
      button "Go" press=go
      text `${label} ${open}`
"#,
    );
    let html = crate::expr_tests::build(&source).unwrap();
    assert!(html.contains(",within:"));
    assert!(html.contains(r#"return {press,event:["click"]}"#));
    assert!(!html.contains(r#"return {press,event:["focus"#));
}
