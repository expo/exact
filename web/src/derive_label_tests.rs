use super::*;

#[test]
fn a_forwarded_label_ignores_unread_row_fields() {
    let compiled = contract::compile(
        r#"type Row = { id: number, title: string, count: number }
component App:
  state rows = [Row(id=1, title="one", count=0)]
  view:
    column:
      for row, i in rows key=row.id:
        Caption(title=i == 0 ? row.title : "-")
component Caption(title: string):
  view:
    text (title == "" ? "Untitled" : title)
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    plan.facts.derive_cache.set(true);
    plan.facts.joined.set(true).unwrap();
    let (id, mut scope) = plan
        .view_nodes()
        .find_map(|(_, node)| {
            node.bindings
                .iter()
                .find(|&id| {
                    let b = plan.binding(id);
                    b.kind == exact_plan::BindingKind::Prop
                        && b.id == exact_kernel_style::PropId::Text as u16
                })
                .map(|id| (id, Scope::at_arm(&plan, node.arm)))
        })
        .unwrap();
    scope.flat = true;
    scope.turns = true;
    let code = plan.binding(id).expr;
    let text = crate::expr::lower(&plan, code, &scope).unwrap();
    let mut census = crate::census::Census::default();
    let read = crate::bindings::value(
        &plan,
        code,
        &scope,
        id,
        format!("(++calls,{text})"),
        &mut census,
    )
    .unwrap();
    crate::tests::run_js(&format!(
        r#"{}{}{}{}
let calls=0;
function caption(title,count,i) {{
    const k='same',items=[[1,title,count],i];
    return {read};
}}
const values=[caption('A',0,0),caption('A',1,0),caption('B',1,0),caption('B',1,1),caption('',1,0)];
if (values.join() !== 'A,A,B,-,Untitled' || calls !== 4) throw Error([values,calls]);
"#,
        prelude(&plan),
        runtime(false, false, false),
        crate::tests::form(crate::bindings::RUNTIME, &["shaped"]),
        census.view_functions.take(),
    ));
}

#[test]
fn joined_rows_share_field_readers_without_sharing_values() {
    let compiled = contract::compile(
        r#"type Card = { title: string, detail: string }
component App:
  state cards = [Card(title="One", detail="A")]
  view:
    column:
      for a in cards key=a.title:
        let first = a.title
        text first
      for b in cards key=b.detail:
        let second = b.title
        let other = b.detail
        text (second + other)
"#,
    )
    .unwrap();
    for (dev, hooks, joined) in [
        (true, false, true),
        (false, true, true),
        (false, false, false),
        (false, false, true),
    ] {
        let mut plan = Plan::new(&compiled);
        plan.facts.development = dev;
        plan.facts.test_hooks = hooks;
        plan.facts.derive_cache.set(true);
        plan.facts.joined.set(joined).unwrap();
        let [first, second, other] = [0, 1, 2].map(|id| {
            let scope = Scope::at_arm(&plan, plan.derives[id].owner);
            call(&plan, id as u32, &scope).unwrap()
        });
        if dev || hooks || !joined {
            assert_ne!(first, second);
            continue;
        }
        assert_eq!(first, second);
        assert_ne!(first, other);
        crate::tests::run_js(&format!(
            r#"{}
const k = 'row', items = [['One','A']];
if ({first} !== 'One') throw Error('first row');
items[0] = ['Two','B'];
if ({second} !== 'Two' || {other} !== 'B') throw Error('replacement row');
"#,
            prelude(&plan)
        ));
    }
}
