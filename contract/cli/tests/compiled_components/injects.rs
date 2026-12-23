use crate::compiled_components::accepted;

pub(super) const BADGES: &str = r#"component App:
  state dark = false
  action flip:
    dark = !dark
  provide:
    tone = dark ? "dark" : "light"
    pressed = dark
  view:
    column:
      button "flip" press=flip testId="flip"
      Badge(label="a")
      Frame():
        Badge(label="b")
      Badge(label="c")
component Frame:
  slot
  provide:
    tone = "frame"
    pressed = true
  view:
    row:
      children
component Badge:
  props:
    label: string
  inject:
    tone: string
    pressed: bool
  derive caption = `${label} ${tone}`
  view:
    row gap=4:
      text caption testId=label aria-pressed=pressed
test "flip":
  expect text "a" == "a light"
  tap "flip"
  expect text "b" == "b dark"
  tap "flip"
  expect text "c" == "c light"
"#;

pub(super) const CHOICES: &str = r#"component App:
  state selected = ""
  action choose(label: string):
    selected = label
  provide:
    current = selected
    pick = choose
  view:
    column:
      Wrap(label="a")
      Wrap(label="b")
      Choice(label="c")
component Wrap(label: string):
  view:
    row:
      Choice(label=label)
component Choice(label: string):
  inject:
    pick: action(string)
    current: string
  action select:
    pick(label)
  view:
    column:
      button appearance="none" press=pick(label) testId=label:
        text `${label}/${current}` testId=`text-${label}`
      button "select" appearance="none" press=select testId=`select-${label}`
test "pick":
  tap "a"
  expect text "text-b" == "b/a"
  tap "select-b"
  expect text "text-c" == "c/b"
  tap "c"
  expect text "text-a" == "a/c"
"#;

#[test]
fn uses_that_read_an_inject_share_one_body() {
    let (compiled, _) = accepted(BADGES);
    assert_eq!(compiled.component_defs.len(), 1);
    assert_eq!(compiled.component_uses.len(), 3);
}

#[test]
fn nested_uses_keep_the_callers_injected_value_and_action() {
    let (plan, _) = accepted(CHOICES);
    assert_eq!(plan.component_defs.len(), 1);
    assert_eq!(plan.str(plan.component_defs[0].name), "Choice");
    assert_eq!(plan.component_uses.len(), 3);
    assert_eq!(plan.component_use_actions.len(), 3);
}

#[test]
fn injected_svg_tints_need_the_same_literal_proof_as_props() {
    let src = r##"component App:
  state color = "#ef4444"
  provide:
    tint = color
  view:
    column:
      Icon()
      Icon()
component Icon:
  inject:
    tint: string
  view:
    svg width=16 height=16 viewBox="0 0 24 24" color=tint:
      path d="M2 2h20v20H2z" fill="currentColor"
"##;
    let (dynamic, inline) = accepted(src);
    assert_eq!(dynamic.encode(), inline.encode());
    let literal = src.replace("tint = color", r##"tint = "#ef4444""##);
    let (shared, _) = accepted(&literal);
    assert_eq!(shared.component_uses.len(), 2);
}

const GROUPS: &str = include_str!("../../../../semantics/corpus/components/slot-bindings.contract");

#[test]
fn slot_bindings_follow_the_nearest_group_and_keep_other_caller_providers() {
    use crate::compiled_components::{boot, find_by_test_id, Event, PropId};
    // The accessible button lowers inline. A plain button also exercises
    // slot arguments passed to a shared body.
    let plain = GROUPS.replace("aria-pressed=(chosen == label)", "appearance=\"none\"");
    let (shared, inline) = accepted(&plain);
    assert_eq!(shared.component_uses.len(), 4);
    for plan in [contract::compile(GROUPS).unwrap(), shared, inline] {
        let mut runner = boot(plan.redecode().unwrap()).unwrap();
        for id in ["two", "three", "four"] {
            let item = find_by_test_id(&runner, id).unwrap();
            runner.dispatch(item, Event::Press).unwrap();
        }
        for (id, value) in [
            ("one", "three"),
            ("two", "two"),
            ("three", "three"),
            ("four", "four"),
        ] {
            let text = find_by_test_id(&runner, &format!("value-{id}")).unwrap();
            let props = &runner.kernel().node(text).unwrap().props;
            assert_eq!(props.str(PropId::Text).unwrap(), format!("caller/{value}"));
        }
    }
}

#[test]
fn slot_bindings_cannot_replace_caller_or_other_slot_bindings() {
    let source = GROUPS.replacen(
        "    prefix =",
        "    chosen = 1\n    pick = 2\n    prefix =",
        1,
    );
    let other = GROUPS.replace("        Group():", "        Other():")
        + "component Other:\n  slot:\n    chosen = 1\n    pick = 2\n  view:\n    children\n";
    for src in [source, other] {
        let err = contract::compile(&src).unwrap_err();
        assert_eq!(err.id, "syntax-slot-name-taken", "{err}");
        assert!(
            err.message.contains("chosen") && err.message.contains("pick"),
            "{err}"
        );
    }
}

#[test]
fn slot_bindings_are_typed_and_only_reach_injects_in_the_fill() {
    let named = GROUPS
        .replace("component Group:", "component Group(@footer?: view):")
        .replace("      children", "      children\n      @footer")
        .replace(
            "        Item(label=\"one\")",
            "        @footer:\n          Item(label=\"one\")",
        );
    let err = contract::compile(&named).unwrap_err();
    assert_eq!(err.id, "syntax-missing-provide", "{err}");

    for (from, to, id) in [
        (
            "chosen = current",
            "chosen = current\n    chosen = current",
            "syntax-duplicate-declaration",
        ),
        ("pick = select", "pick = 42", "type-action-provide-shape"),
        (
            "      children",
            "      Item(label=\"body\")\n      children",
            "syntax-missing-provide",
        ),
        (
            "    column:",
            "    column:\n      Item(label=\"outside\")",
            "syntax-missing-provide",
        ),
        ("Item(label=\"one\")", "text chosen", "type-unknown-name"),
    ] {
        let err = contract::compile(&GROUPS.replace(from, to)).unwrap_err();
        assert_eq!(err.id, id, "{err}");
    }
}
