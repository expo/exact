use super::*;

#[test]
fn short_circuit_chains_print_each_operand_once() {
    let mut js = "(start)".to_owned();
    for _ in 0..6 {
        js = conditional(&js, "ready", &js);
        js = conditional(&format!("(!{js})"), "allow", &js);
    }
    assert_eq!(js.matches("start").count(), 1);
    assert_eq!(js.matches("||").count(), 6);
    assert_eq!(js.matches("&&").count(), 6);
}

#[test]
fn badge_ink_tests_presence_without_structural_equality() {
    let html = crate::expr_tests::build(
        r#"component App:
  state ink: string? = none
  action change:
    ink = some("low.ink")
  view:
    column:
      button "Change" press=change
      text "Fixed" color-scheme=(match some("low.ink") { case some(_) => none, case none => "dark" })
      text "Live" color-scheme=(match ink { case some(_) => none, case none => "light" })
"#,
    )
    .unwrap();
    assert!(html.contains("color-scheme:light;"));
    assert!(!html.contains("color-scheme:dark;"));
    assert!(!html.contains("const equal="));
}

#[test]
fn seeded_option_matches_read_each_subject_once() {
    let compiled = contract::compile(
        r#"fn part(s: string) -> string = match s.split("/").at(0) { case some(x) => x, case none => "missing" }
component App:
  state raw = "a/b"
  derive chain = part(part(part(part(part(raw)))))
  derive nested = match raw.split("/").at(1) {
    case some(x) => match x.split(":").at(1) { case some(y) => x + y + y, case none => x },
    case none => "missing"
  }
  derive label = match raw.split("/").at(1) {
    case some(x) => x == "b" ? "short" : "long",
    case none => "missing"
  }
  action pick:
    match raw.split("/").at(1):
      some(x):
        raw = x
      none:
        raw = "missing"
  view:
    button press=pick:
      text (chain + nested + label)
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let chain = crate::expr::expr(&plan, plan.derives[0].body).unwrap();
    let nested = crate::expr::expr(&plan, plan.derives[1].body).unwrap();
    let mut scope = Scope::default();
    scope.turns = true;
    let action = crate::expr::lower(&plan, plan.actions[0].body, &scope).unwrap();
    scope.string_choices = true;
    let (label, _) = crate::expr::finite(&plan, plan.derives[2].body, &scope, &mut |v| {
        Ok(quote(v.as_str().unwrap()))
    })
    .unwrap();
    assert_eq!(chain.matches(".split(").count(), 5);
    assert_eq!(nested.matches(".split(").count(), 2);
    let probe = format!(
        r#"let reads = 0;
const at = Array.prototype.at;
Array.prototype.at = function(i) {{ reads++; return at.call(this, i); }};
for (const [s0, first, rest, count, label, picked] of [
    ["", "", "missing", 1, "missing", "missing"],
    ["a/b", "a", "b", 2, "short", "b"],
    ["a/b:c", "a", "b:ccc", 2, "long", "b:c"]
]) {{
    reads = 0;
    if ({chain} !== first || reads !== 5) throw Error("chain " + s0);
    reads = 0;
    if ({nested} !== rest || reads !== count) throw Error("nested " + s0);
    reads = 0;
    if ({label} !== label || reads !== 1) throw Error("label " + s0);
    let result;
    const write = (slot, value) => result = value;
    reads = 0;
    {action}
    if (result !== picked || reads !== 1) throw Error("pick " + s0);
}}"#
    );
    crate::tests::run_js(&probe);
}

#[test]
fn an_actions_arguments_are_bound_in_one_call() {
    let html = crate::expr_tests::build(
        r#"source save() -> string:
  url "https://expr.example/save"
  method "POST"
component App:
  state first = "a"
  state seen = ""
  derive joined = first + "!"
  mutation saved as shape string
  action edit(value: string):
    first = value
  action pick(left: string, right: string):
    seen = left + right
  action submit:
    send saved = save()
  view:
    column:
      input value=first input=edit aria-label="First"
      button "Pick" press=pick(first, joined)
      button "Save" press=submit
      text seen
"#,
    )
    .unwrap();
    let (_, call) = html.split_once("((p0,p1)=>{").expect("one call");
    let (_, values) = call.split_once("})(").unwrap();
    let values = values.split(");").next().unwrap();
    assert!(!values.contains("=>"), "{values}");
}

#[test]
fn a_checked_choice_runs_only_the_selected_initializer_before_writing() {
    let compiled = contract::compile(
        r#"component App:
  state name = "item"
  state first = true
  action pick:
    name = first ? name + "!" : (name + "?").trim()
  view:
    button press=pick:
      text name
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let mut scope = Scope::default();
    scope.turns = true;
    let pick = crate::expr::lower(&plan, plan.actions[0].body, &scope).unwrap();
    assert_eq!(pick.matches("var ").count(), 1, "{pick}");
    crate::tests::run_js(&format!(
        r#"for (const s1 of [true, false]) {{
    const s0 = " item", trace = [];
    const $concat = (a,b) => {{ trace.push(b); return a+b; }};
    const write = (id, value) => trace.push(value);
    {pick}
    if (trace.join() !== (s1 ? "!, item!" : "?,item?")) throw Error(trace);
}}"#
    ));
}
