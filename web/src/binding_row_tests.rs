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
fn a_list_can_compare_the_fields_it_reads_from_a_checked_record() {
    let compiled = contract::compile(
        r#"type Report = { title: string, rows: number[], stamp: number, promo: bool }
component App:
  state stamp = 0
  derive report = Report(title="Sale", rows=[1, 2], stamp=stamp + 1, promo=false)
  derive title = report.title
  derive products = report.rows
  derive all = report
  derive newest = report.stamp
  action tick:
    stamp = stamp + 1
  view:
    column:
      for n in products key=n:
        button title press=tick
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let read = |ids: &[usize]| {
        let codes = ids.iter().map(|&i| plan.derives[i].body).collect();
        inputs(&plan, codes, &Scope::default()).unwrap()
    };
    assert_eq!(read(&[1]), ["d0('')?.[0]"]);
    assert_eq!(read(&[1, 2, 1]), ["(v=>[v?.[0],v?.[1]])(d0(''))"]);
    assert_eq!(read(&[4, 2, 1]), ["(v=>[v?.[0],v?.[1],v?.[2]])(d0(''))"]);
    assert_eq!(read(&[1, 2, 3]), ["d0('')"]);
    assert_eq!(read(&[3, 2, 1]), ["d0('')"]);
    for kind in [Version::Text, Version::Visit { text: false }] {
        let codes = vec![plan.derives[1].body, plan.derives[2].body];
        let inputs = version_inputs(&plan, codes, &Scope::default(), kind, false).unwrap();
        assert_eq!(inputs.values, ["d0('')"]);
    }
}

#[test]
fn a_checked_record_can_change_without_changing_a_label() {
    let compiled = contract::compile(
        r#"type Product = { status: string, revision: number, extra: bool }
type Screen = { pointer: string }
component App:
  resource screen = exactViewport() as shape Screen
  state n = 0
  derive product = Product(status=screen.pointer, revision=n+1, extra=true)
  derive touch = product.status == "coarse"
  derive mouse = product.status != "coarse"
  derive fine = product.status == "fine"
  derive revision = product.revision
  derive status = product.status
  derive all = product
  action update:
    n = n+1
  view:
    column:
      button "Update" press=update
      text `${touch} ${mouse} ${fine} ${revision}`
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let scope = Scope::default();
    let read = |ids: &[usize], kind| {
        let codes = ids.iter().map(|&i| plan.derives[i].body).collect();
        let inputs = version_inputs(&plan, codes, &scope, kind, false).unwrap();
        inputs.values
    };
    for kind in [Version::Full, Version::Text] {
        assert_eq!(read(&[1, 2], kind), [r#"d0('')?.[0]==="coarse""#]);
        for ids in [[1, 4], [4, 1], [1, 6], [6, 1]] {
            assert_eq!(read(&ids, kind), ["d0('')"]);
        }
    }
    for ids in [[1, 3], [3, 1], [1, 5], [5, 1]] {
        assert_eq!(read(&ids, Version::Full), ["d0('')?.[0]"]);
    }
    assert_eq!(read(&[4, 5], Version::Full), ["d0('')"]);
    assert_eq!(read(&[1], Version::Visit { text: false }), ["d0('')?.[0]"]);
    assert_eq!(read(&[1], Version::Visit { text: true }), ["d0('')"]);
    assert_eq!(read(&[1], Version::Resource), ["d0('')", "d0('')?.[0]"]);
}

#[test]
fn a_nested_read_keeps_the_common_path_of_every_use() {
    let raw = contract::compile(
        r#"type Palette = { label: string, colors: string[] }
type Panel = { count: number, palette: Palette }
component App:
  state panel = Panel(count=1, palette=Palette(label="Cool", colors=["Blue"]))
  derive next = Panel(count=panel.count + 1, palette=panel.palette)
  action clear:
    panel = Panel(count=2, palette=Palette(label="Warm", colors=[]))
  view:
    column:
      text `${panel.count} ${next.count}`
      button "Clear" press=clear
      column:
        text panel.palette.label
        text next.palette.label
        column:
          text panel.palette.colors.join(",")
          text next.palette.colors.join(",")
          for color in panel.palette.colors key=color:
            text color
"#,
    )
    .unwrap();
    let plan = Plan::new(&raw);
    let scope = Scope::default();
    let deps = |parent| inputs(&plan, codes(&plan, parent, None).0, &scope).unwrap();
    let list = plan.regions[0].parent.unwrap();
    assert_eq!(deps(Some(list)), ["d0('')?.[1]?.[1]", "s0?.[1]?.[1]"]);
    let view = deps(plan.node(list).parent);
    assert_eq!(view, ["d0('')?.[1]", "s0?.[1]"]);
    assert_eq!(deps(None), ["d0('')", "s0"]);
    let members = version_inputs(
        &plan,
        vec![plan.regions[0].subject],
        &scope,
        Version::Membership(&view),
        false,
    )
    .unwrap();
    assert_eq!(members.values, ["s0?.[1]"]);
}
