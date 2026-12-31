use super::*;

#[test]
fn identical_rows_share_the_reader_and_keep_distinct_keys() {
    let compiled = contract::compile(
        r#"component App:
  state label = "Quantity"
  view:
    column:
      text "Available"
      text "Available"
      text label
"#,
    )
    .unwrap();
    let mut plan = Plan::new(&compiled);
    plan.facts.release_single_session = true;
    plan.facts.flat_view.set(true);
    plan.facts.binding_graph.set(true);
    assert!(!cache_runtime(&plan, false, false, false, false).contains("??id"));
    let mut census = Default::default();
    let view = crate::resource::children(&plan, None, None, &mut census).unwrap();
    let functions = census.view_functions.take();
    assert_eq!(functions.matches("Available").count(), 1, "{functions}");
    for scoped in [false, true] {
        let runtime = cache_runtime(&plan, scoped, false, false, scoped);
        let scopes = if scoped {
            scope_runtime(&plan, "", None)
        } else {
            String::new()
        };
        crate::tests::run_js(&format!(
            r#"import assert from 'node:assert/strict';
{EQUALITY}{scopes}{runtime}{functions}
const s0='Quantity',rows=k=>{view};
const [a,b]=rows(':a')[0].children;
assert.deepEqual([a.key,b.key,rows(':b')[0].children[0].key],['n1:a','n2:a','n1:b']);
assert.strictEqual(a,rows(':a')[0].children[0]);
"#
        ));
    }
}

#[test]
fn a_derived_record_can_keep_its_rows_while_the_caption_changes() {
    let compiled = contract::compile(
        r#"type Report = { rows: string[], label: string }
source read() -> Report:
  url "https://example.org/report"
component App:
  state name = "April"
  resource report = read() as shape Report
  derive display = report with { label: name + " report" }
  action rename:
    name = "May"
  view:
    column:
      button "Rename" press=rename
      text display.label
      for item in display.rows key=item:
        text item
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let scope = Scope::default();
    let rows = vec![plan.regions[0].subject];
    let (both, _) = codes(&plan, None, None);
    let view = inputs(&plan, both, &scope).unwrap();
    assert_eq!(view, ["d0('')"]);
    assert_eq!(
        inputs(&plan, rows.clone(), &scope).unwrap(),
        ["d0('')?.[0]"]
    );
    let members = version_inputs(&plan, rows, &scope, Version::Membership(&view), false).unwrap();
    assert_eq!(members.values, view);
}
