//! A large page, where equal calls of a component hold the same nodes for the checks.

/// A page with enough text that its later calls are shared. They start at line `FIRST`.
fn page(calls: &str, components: &str) -> String {
    let text = "      text \"\"\n".repeat(FIRST as usize - 5);
    format!("component App\n  view\n    column\n      text \"a\"\n{text}{calls}{components}")
}

const FIRST: u32 = 8_200;

/// The nodes of a shared call have the spans of the first one. What is wrong with an argument is
/// still said at every call that writes it.
#[test]
fn a_finding_at_an_argument_is_reported_at_each_call() {
    const COUNTED: &str = "component Counted(of: number)
  view
    text `{of}`
";
    const ICON: &str = "component Icon(name: string)
  view
    image name alt=\"\"
";
    let at = |call: &str| format!("      {call}\n").repeat(3);
    let app = std::path::Path::new("App.contract");
    let counted = page(&at("Counted(of=missing)"), COUNTED);
    let errors = contract::compile_path_source_all(app, &counted, false)
        .err()
        .unwrap();
    let (plan, warnings) = contract::compile_warned(&page(&at("Icon(name=\"symbol:plus\")"), ICON));
    plan.unwrap();
    for (found, id) in [
        (errors, "type-unknown-name"),
        (warnings, "lower-symbol-alias"),
    ] {
        let found = found.iter().filter(|e| e.id == id);
        let lines: Vec<_> = found.map(|e| e.span.line).collect();
        assert_eq!(lines, [FIRST, FIRST + 1, FIRST + 2], "{id}");
    }
}

/// Each instance has its own state in the plan, although the checks read one declaration.
#[test]
fn shared_calls_keep_a_state_for_each_instance() {
    let calls = "      Flip()\n".repeat(3);
    let flip = "component Flip
  state on = false
  action flip
    on = !on
  view
    button appearance=\"none\" press=flip aria-label=\"flip\"
      if on
        text \"on\"
";
    let (plan, warnings) = contract::compile_warned(&page(&calls, flip));
    let plan = plan.unwrap();
    assert_eq!(warnings, []);
    let names = plan.slots.iter().map(|slot| plan.str(slot.name));
    let states = names.filter(|name| name.starts_with("on#")).count();
    assert_eq!(states + plan.component_uses.len(), 3);
}
