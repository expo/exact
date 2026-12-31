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

#[test]
fn checking_for_none_needs_no_structural_comparison() {
    let compiled = contract::compile(
        r#"type Pick = { name: string }
component App:
  state first: Pick? = none
  state second: Pick? = none
  derive empty = first == none
  derive present = second != none
  derive same = first == second
  action choose:
    first = some(Pick(name="One"))
    second = some(Pick(name="Two"))
  view:
    button `${empty} ${present} ${same}` press=choose
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let read = |i: usize| crate::expr::expr(&plan, plan.derives[i].body).unwrap();
    assert_eq!(read(0), "(s0===null)");
    assert_eq!(read(1), "(s1!==null)");
    assert!(read(2).contains("equal("));
    let keys =
        |i: usize| crate::derive::inputs(&plan, plan.derives[i].body, &Scope::default()).unwrap();
    assert_eq!(keys(0), ["s0===null"]);
    assert_eq!(keys(1), ["s1===null"]);
    assert_eq!(keys(2), ["s0", "s1"]);
    let scope = Scope::default();
    let view = |ids: &[usize]| {
        let reads = ids.iter().map(|&i| plan.derives[i].body).collect();
        inputs(&plan, reads, &scope).unwrap()
    };
    assert_eq!(view(&[0, 1]), ["s0===null", "s1===null"]);
    let both = view(&[0, 2, 1]);
    assert_eq!(both, ["s0", "s1"]);
    let guard = vec![plan.derives[0].body];
    let covered = version_inputs(&plan, guard, &scope, Version::Membership(&both), false).unwrap();
    assert_eq!(covered.values, ["s0"]);
    plan.facts.derive_cache.set(true);
    for id in 0..3 {
        crate::derive::call(&plan, id, &scope).unwrap();
        assert_eq!(
            plan.facts.derive_functions.borrow()[&id]
                .render_raw(id)
                .contains("derived("),
            id == 2
        );
    }
}

#[test]
fn adding_a_track_to_a_selection_keeps_the_other_rows() {
    use crate::component_factories::component_dom;
    let page = crate::expr_tests::build(
        r#"type Track = { id: number }
component App:
  state picked = range(31)
  action add(id: number):
    picked = picked.concat([id])
  view:
    column:
      for track in [Track(id=32), Track(id=1), Track(id=31)] key=track.id:
        let missing = !picked.includes(track.id)
        button press=add(track.id) aria-pressed=!missing:
          text (missing ? "Add" : "Added")
      text `Total ${picked.length}`
"#,
    )
    .unwrap();
    component_dom::run(
        &component_dom::extract_scripts(&page),
        r#"
const assert = require('node:assert/strict');
const tracks = buttons(root);
const before = tracks.map(n => n._row);
assert.ok(before.every(Boolean));
tracks[2].onclick(ev());
assert.deepEqual(walk(root), ['Add', 'Added', 'Added', 'Total 32']);
assert.deepEqual(tracks.map((n,i) => n._row === before[i]), [true,true,false]);
const atLimit = tracks.map(n => n._row);
tracks[0].onclick(ev());
assert.deepEqual(walk(root), ['Added', 'Added', 'Added', 'Total 33']);
assert.ok(tracks.every((n,i) => n._row !== atLimit[i]));
"#,
    );
}

#[test]
fn membership_reads_a_local_or_derived_selection_once() {
    let compiled = contract::compile(
        r#"component App:
  state size = 2
  derive selected = range(size)
  action more:
    size = size + 1
  view:
    column:
      button "More" press=more
      for n in [1, 2] key=n:
        Queue(start=n, selected=selected)

component Queue(start: number, selected: number[]):
  state picked = [start]
  action add(id: number):
    picked = picked.concat([id])
  view:
    column:
      for track in [1, 2, 3] key=track:
        let local = picked.includes(track)
        let shared = selected.includes(track)
        button press=add(track):
          text `${local} ${shared}`
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let arm = plan.regions[1].arms.iter().next().unwrap();
    let mut scope = Scope::at_arm(&plan, arm);
    scope.flat = true;
    scope.instances = true;
    let (codes, _) = codes(&plan, None, Some(arm));
    let deps = inputs(&plan, codes, &scope).unwrap();
    assert_eq!(deps.len(), 2, "{deps:?}");
    let inputs = deps.join(",");
    crate::tests::run_js(&format!(
        r#"import assert from 'node:assert/strict';
let local = 0, shared = 0;
const k = '', v1 = 2;
const routeLocal = () => (local++, {{value:[1]}});
const d0 = () => (shared++, [2]);
assert.deepEqual([{inputs}].sort(), [false, true]);
assert.deepEqual([local, shared], [1, 1]);
"#
    ));
}

#[test]
fn labels_of_one_nested_record_share_their_row() {
    let page = crate::expr_tests::build(
        r#"type Settings = { mode: string, stamp: number }
type Panel = { settings: Settings, caption: string }
component App:
  state panel = Panel(settings=Settings(mode="list", stamp=1), caption="One")
  action rename:
    panel = panel with { caption: panel.caption + "!" }
  view:
    column:
      button "Rename" press=rename
      text panel.caption
      column:
        for n in range(48) key=n:
          row:
            text `Mode ${panel.settings.mode} ${n}`
            text `Stamp ${panel.settings.stamp} ${n}`
"#,
    )
    .unwrap();
    // One entry for each row reads the nested record. Its labels need no entries of their own.
    assert_eq!(page.matches("k,[s0?.[0],v]").count(), 1);
    assert!(!page.contains("k,[s0,v]"));
}
