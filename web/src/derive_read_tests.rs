use super::*;

#[test]
fn callback_membership_indexes_repeated_reads_during_one_evaluation() {
    let source = r#"component App:
  state items = [0,1,2,3]
  state allow = [1,2]
  derive selected = allow
  derive found = items.filter(x => x > 0 && selected.includes(x) && allow.includes(x))
  view:
    text found.length.toString()
"#;
    let compiled = contract::compile(source).unwrap();
    let plan = Plan::new(&compiled);
    plan.facts.derive_cache.set(true);
    let read = call(&plan, 1, &Scope::default()).unwrap();
    let script = format!(
        r#"let s0=[0],s1=Array(100).fill(1);
const read=()=>{read};
let builds=0;
class Set extends globalThis.Set {{
    constructor(values) {{super(values); if(values===s1)builds++}}
}}
{}{}
if(read().length || builds)throw Error("early");
s0=[1,2,1];
if(read().join()!=="1,1" || builds)throw Error("short");
s0=Array(40).fill(1).concat([2,3,1]);
if(read().length!==41 || builds!==2)throw Error("repeated");
s1=Array(100).fill(2);
if(read().join()!=="2" || builds!==3)throw Error("stale");
s1=[3];
if(read().join()!=="3" || builds!==3)throw Error("small");
"#,
        prelude(&plan),
        runtime(false, false, false)
    );
    let repeated = script.replace("$membersd0??=$membership", "$membersd0=$membership");
    let stale = format!("let $membersd0;{}", script.replace("let $membersd0;", ""));
    for (fault, code) in [("", script), ("repeated", repeated), ("stale", stale)] {
        let output = crate::tests::bun::run(&code);
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), fault.is_empty(), "{error}");
        assert!(error.contains(fault), "{fault}: {error}");
    }
}

#[test]
fn action_reads_the_root_once_per_nonempty_scan_that_needs_it() {
    let compiled = contract::compile(
        r#"component App:
  state items = [0, 1, 2, 3]
  state wanted = 2
  state found = 0
  derive picked = wanted + 0
  action count:
    found = items.filter(x => x > 0 && x <= picked).length
    found = items.filter(x => x > 0 && x > picked).length
  view:
    button "Count" press=count
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    plan.facts.derive_cache.set(true);
    let mut scope = Scope::default();
    scope.turns = true;
    let action = crate::expr::lower(&plan, plan.actions[0].body, &scope).unwrap();
    let check = |action: &str| {
        format!(
            r#"{}
let s0, s1, reads, counts;
function d0() {{ reads++; return s1; }}
function write(_, value) {{ counts.push(value); }}
function count() {{ {action} }}
for (const [items, wanted, expected, n] of [
    [[], 1, '0,0', 0], [[0,0], 2, '0,0', 0],
    [[1,1,2], 1, '2,1', 2], [[1,1,2], 2, '3,0', 2]
]) {{
    s0=items; s1=wanted; reads=0; counts=[];
    count();
    if (counts.join()!==expected || reads!==n) throw Error([counts, reads]);
}}"#,
            include_str!("finite.js")
        )
    };
    crate::tests::run_js(&check(&action));
    assert!(!execute(&check(&action.replace("??=", "="))));
}
