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

#[test]
fn shared_calls_in_a_live_derive_keep_nested_arguments_in_scope() {
    let source = r#"fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
component App:
  state n = 2
  derive label = `${score(score(n + 1, 2), n + 3)} ${score(n + 1, score(n + 2, n + 1))}`
  action more:
    n = n + 1
  view:
    column:
      text label
      button "More" press=more
"#;
    let plan = contract::compile(source).unwrap();
    assert_eq!(plan.functions.len(), 1);
    let js = super::expr(&crate::plan::Plan::new(&plan), plan.derives[0].body).unwrap();
    let run = crate::tests::run_js(&format!("const s0=2; console.log({js})"));
    assert_eq!(run, b"3924 2997\n");
}

#[test]
fn shared_arithmetic_initializes_live_state_and_folds_fixed_styles() {
    let source = r#"fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
fn step(x: number) -> number = x < 100 ? 200 : 400
component App:
  state n = score(1, 2)
  state base = 1
  derive size = score(base, 2)
  action more:
    n = step(n)
  view:
    column:
      text `${n} ${score(n, 5)}` width=size
      button "More" press=more
"#;
    let plan = contract::compile(source).unwrap();
    assert_eq!(plan.functions.len(), 1);
    let web = crate::plan::Plan::new(&plan);
    assert_eq!(
        crate::bindings::evaluate(&web, plan.derives[0].body),
        Some(exact_plan::Value::Number(64.))
    );
    for app in [source, &source.replace("column:", "column padding-top=n:")] {
        let page = build(app).unwrap();
        assert!(page.contains("64 2068"), "{page}");
    }
}

#[test]
fn shared_calls_keep_turn_order_and_checked_numeric_segments() {
    let source = r#"routes nav
  home "/"
    item "/items/:id"
  notfound
type Row = { n: number }
fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
component App
  state n = 1e21
  state row = Row(n=1)
  state out = 0
  action more
    let next = score(n, 3)
    n = 0
    out = next
  action openNum
    nav = push(nav, path("item", `${score(n, 1)}`))
  action openRow
    nav = push(nav, path("item", `${score(row.n, 1)}`))
  view
    column
      text `${out}`
      button "More" press=more
      button "Number" press=openNum
      button "Field" press=openRow
"#;
    let plan = contract::compile(source).unwrap();
    assert_eq!(plan.functions.len(), 1);
    let web = crate::plan::Plan::new(&plan);
    let mut scope = super::Scope::default();
    scope.turns = true;
    let js = |i: usize| super::lower(&web, plan.actions[i].body, &scope).unwrap();
    let (write, num, field) = (js(0), js(1), js(2));
    assert!(
        write.find('%').unwrap() < write.find("write(").unwrap(),
        "{write}"
    );
    assert!(
        num.contains(".replace('+','%2B')") && !num.contains("urlEncode("),
        "{num}"
    );
    assert!(field.contains("urlEncode("), "{field}");
}

#[test]
fn selection_count_indexes_the_selection_in_plain_and_metered_scripts() {
    let src = r#"component App:
  state visible: number[256] = []
  state selected: number[256] = []
  derive count = visible.filter(id => selected.includes(id)).length
  view:
    text count.toString()
"#;
    let raw = contract::compile(src).unwrap();
    let plan = crate::plan::Plan::new(&raw);
    let code = raw.derives[0].body;
    let plain = super::expr(&plan, code).unwrap();
    let metered = super::lower(
        &plan,
        code,
        &super::Scope {
            page: true,
            ..Default::default()
        },
    )
    .unwrap();
    crate::tests::run_js(&format!(
        r#"
const s0 = Array.from({{length:256}}, (_,i)=>i), s1 = s0.map(i=>i+256);
let pageSteps = 512, kept = 0;
function pageSize() {{ kept++; }}
function count() {{ return {metered} }}
if (count() !== 0) throw Error('disjoint pages');
pageSteps--;
try {{ count(); throw Error('undercharged'); }}
catch(e) {{ if(e.message !== 'IterationLimit') throw e; }}
s0.splice(0,256,NaN,-0,2,2,8);
s1.splice(0,256,2,NaN,2,0);
s1.includes = () => {{ throw Error('rescanned'); }};
if ({plain} !== 4 || count() !== 4 || kept !== 4) throw Error('membership');
"#
    ));
}

#[test]
fn selection_count_shares_a_length_with_another_branch() {
    let source = r#"component App:
  state visible = ["a", "b", "b"]
  state selected = ["b", "b"]
  state all = false
  derive count = (all ? visible : visible.filter(id => selected.includes(id))).length
  view:
    text count.toString()
"#;
    let raw = contract::compile(source).unwrap();
    let js = super::expr(&crate::plan::Plan::new(&raw), raw.derives[0].body).unwrap();
    let run = crate::tests::bun::run(&format!(
        "const s0=['a','b','b'],s1=['b','b'],read=s2=>{js};console.log(read(false),read(true))"
    ));
    assert_eq!(run.stdout, b"2 3\n", "{js}");
}

#[test]
fn repeated_each_over_closed_record_list_interns_once_and_preserves_runtime_semantics() {
    let src = r##"type Entry = { glyph: string, icon: string, filled: bool }

fn iconTable() -> Entry[] = [
  Entry(glyph="a", icon="person.crop.circle", filled=true),
  Entry(glyph="b", icon="storefront.circle", filled=true),
  Entry(glyph="c", icon="plus.circle", filled=true),
  Entry(glyph="d", icon="photo.badge.plus", filled=false),
  Entry(glyph="e", icon="sparkles.rectangle.stack", filled=true),
  Entry(glyph="f", icon="bookmark.circle.fill", filled=false)
]

fn singletonTable() -> Entry[] = [
  Entry(glyph="x", icon="singleton.only.one", filled=true),
  Entry(glyph="y", icon="singleton.only.two", filled=false),
  Entry(glyph="z", icon="singleton.only.three", filled=true),
  Entry(glyph="w", icon="singleton.only.four", filled=false)
]

component App:
  state q1 = "a"
  state q2 = "b"
  state q3 = "c"
  state escaped: Entry[] = []
  state dynIcon = "star.circle"
  action escapeAndMutate:
    escaped = iconTable().filter(x => x.glyph == q1).map(x => x).concat([Entry(glyph="z", icon="mutated.copy", filled=false)])
    q1 = q1 == "a" ? "d" : "a"
  derive r1 = iconTable().filter(x => x.glyph == q1).map(x => x.icon).join(",")
  derive r2 = iconTable().filter(x => x.filled && x.glyph == q2).map(x => x.icon).join(",")
  derive r3 = iconTable().filter(x => x.glyph == q3).map(x => `${x.glyph}:${x.icon}`).join(",")
  derive rSingle = singletonTable().filter(x => x.glyph == "x").map(x => x.icon).join(",")
  derive rDyn = [Entry(glyph="a", icon=dynIcon, filled=true), Entry(glyph="b", icon="storefront.circle", filled=true), Entry(glyph="c", icon="plus.circle", filled=true), Entry(glyph="d", icon="photo.badge.plus", filled=false)].filter(x => x.glyph == q1).map(x => x.icon).join(",")
  view:
    column:
      button "Mutate" press=escapeAndMutate
      text r1 testId="r1"
      text r2 testId="r2"
      text r3 testId="r3"
      text rSingle testId="rs"
      text rDyn testId="rd"
      text (escaped.map(x => x.icon).join(",")) testId="esc"
"##;
    let html = build(src).unwrap();
    let defs: Vec<_> = html.match_indices("const $ct_").collect();
    assert_eq!(
        defs.len(),
        1,
        "only repeated closed table should intern; singleton must stay inline"
    );
    let name_start = defs[0].0 + "const ".len();
    let name_end = name_start + html[name_start..].find('=').unwrap();
    let name = &html[name_start..name_end];
    assert_eq!(
        html.matches("sparkles.rectangle.stack").count(),
        1,
        "repeated table body must appear only once in {name}"
    );
    assert!(
        html.matches(name).count() >= 4,
        "expected 1 def + >=3 refs to {name}, got {}",
        html.matches(name).count()
    );
    assert!(
        html.contains("singleton.only.three"),
        "singleton table must stay inline"
    );
    assert_eq!(
        html.matches("photo.badge.plus").count(),
        2,
        "1 in interned table + 1 in dynamic inline list"
    );

    // Web vs native CoreEngine parity.
    let ids = ["r1", "r2", "r3", "rs", "rd", "esc"].map(String::from);
    let [shown] = pages(&[html.clone()], &ids).try_into().unwrap();
    assert_eq!(shown, engine(src, &ids), "web vs native parity");

    // Net UTF-8 byte savings vs unshared lowering of the 3 repeated derives + action.
    let compiled = contract::compile(src).unwrap();
    let measure = |shares_fns: bool| -> usize {
        let wp = crate::plan::Plan::new(&compiled);
        let mut sc = super::Scope::default();
        sc.shares_fns = shares_fns;
        let mut code = String::new();
        for d in &wp.derives {
            code.push_str(&super::lower(&wp, d.body, &sc).unwrap());
        }
        for a in &wp.actions {
            code.push_str(&super::lower(&wp, a.body, &sc).unwrap());
        }
        super::fns::inline_singleton_const_tables(&wp, &mut code, &[]);
        let defs = super::fns::definitions(&wp, &[&code]);
        code.len() + defs.len()
    };
    let shared_bytes = measure(true);
    let unshared_bytes = measure(false);
    assert!(
        shared_bytes < unshared_bytes,
        "expected net UTF-8 byte savings: shared={shared_bytes} vs unshared={unshared_bytes}"
    );

    // Runtime mutation-isolation check: filtering/mapping/concatenating leaves `$ct_` untouched.
    let def_slice = &html[defs[0].0..];
    let def_stmt = &def_slice[..def_slice.find(';').unwrap() + 1];
    let js_probe = format!(
        "{def_stmt} const before = JSON.stringify({name}); let esc = {name}.filter(x => x[0]==='a').map(x => x).concat([['z','mutated.copy',false]]); esc = esc.map(x => [x[0],'changed',!x[2]]); if (JSON.stringify({name}) !== before) throw Error('mutated'); if (esc[0][1] !== 'changed' || {name}[0][1] !== 'person.crop.circle') throw Error('aliased'); console.log('ISOLATION_OK');"
    );
    let out = crate::tests::run_js(&js_probe);
    assert!(
        String::from_utf8_lossy(&out).contains("ISOLATION_OK"),
        "runtime isolation check failed: {out:?}"
    );
}

#[test]
fn const_table_collision_probing_route_merge_and_scanner_safety() {
    let src = "component App:\n  view:\n    text \"ok\"\n";
    let compiled = contract::compile(src).unwrap();
    let wp = crate::plan::Plan::new(&compiled);
    let ct_name = super::fns::intern_const_table(&wp, "[[1,2,3],[4,5,6]]");
    assert_eq!(
        super::fns::intern_const_table(&wp, "[[1,2,3],[4,5,6]]"),
        ct_name,
        "identical literal reuses exact name"
    );

    // Local hash-collision probing allocates `<name>_1`.
    let wp2 = crate::plan::Plan::new(&compiled);
    let _ = super::fns::intern_const_table(&wp2, "[[1,2,3],[4,5,6]]");
    wp2.facts
        .printed_fns
        .borrow_mut()
        .get_mut(&ct_name)
        .unwrap()
        .definition = format!("const {ct_name}=[[9,9,9]];");
    let probed = super::fns::intern_const_table(&wp2, "[[1,2,3],[4,5,6]]");
    assert_eq!(
        probed,
        format!("{ct_name}_1"),
        "collision must probe to distinct suffix"
    );

    // Cross-route merge resolves same-key/different-value collision via rename without touching strings or regexes.
    let mut dst = wp.facts.printed_fns.borrow().clone();
    let mut incoming = crate::expr::fns::Printed::new();
    let mut colliding = dst[&ct_name].clone();
    colliding.definition = format!("const {ct_name}=[[9,9,9]];");
    incoming.insert(ct_name.clone(), colliding);
    let renames = super::fns::merge_printed(&mut dst, incoming);
    assert_eq!(renames, vec![(ct_name.clone(), format!("{ct_name}_1"))]);
    let mut script = format!(
        "const re=/[!'()*]/g;const msg=\"{ct_name}\";const r=`{ct_name} ${{{ct_name}.length}}`;return {ct_name}.filter(x=>x);"
    );
    super::fns::rewrite_const_refs(&mut script, &renames);
    assert!(script.contains(&format!("const msg=\"{ct_name}\";")));
    assert!(script.contains(&format!("const r=`{ct_name} ${{{ct_name}_1.length}}`;")));
    assert!(script.contains(&format!("return {ct_name}_1.filter(x=>x);")));

    // Singleton inlining ignores quoted strings, respects `after` scripts, and rejects prefix matches.
    let mut s_quote = format!("const label=\"{ct_name}\";const x={ct_name}.filter(f);");
    super::fns::inline_singleton_const_tables(&wp, &mut s_quote, &[]);
    assert_eq!(
        s_quote,
        format!("const label=\"{ct_name}\";const x=[[1,2,3],[4,5,6]].filter(f);")
    );
    let mut main_only_quote = format!("const label=\"{ct_name}\";");
    let after_ref = format!("{ct_name}.filter(f)");
    super::fns::inline_singleton_const_tables(&wp, &mut main_only_quote, &[after_ref.as_str()]);
    assert_eq!(main_only_quote, format!("const label=\"{ct_name}\";"));
    assert!(
        super::fns::definitions(&wp, &[main_only_quote.as_str(), after_ref.as_str()])
            .contains(&format!("const {ct_name}=[[1,2,3],[4,5,6]];"))
    );
    assert!(super::fns::definitions(&wp, &[main_only_quote.as_str()]).is_empty());
    assert!(super::fns::definitions(&wp, &[&format!("{ct_name}_extra")]).is_empty());
}
