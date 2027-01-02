//! Which calls share a body when a command names an `id`.
use super::lower_with_options;

const PARTS: &str = r#"component MyBtn(label: string, id: string = ""):
  slot
  state down = false
  action pressDown:
    down = true
  view:
    button id=id appearance="none" pointerdown=pressDown aria-label=label:
      children
component Named(name: string):
  view:
    MyBtn(label=name, id=name):
      text name
component Provided(name: string):
  inject:
    key: string
  view:
    MyBtn(label=name, id=key):
      text name
component Leaf(label: string):
  view:
    text label
"#;

/// The shared `MyBtn` calls of a page with this target, these calls and this many others.
fn shared(target: &str, calls: &str, others: usize, options: crate::LowerOptions) -> usize {
    let others = "      Leaf(label=\"leaf\")\n".repeat(others);
    let source = format!(
        r#"component App:
  provide:
    key = "a"
  state live = "live"
  action go:
    live = "later"
    focus("{target}")
  view:
    column:
      button "Go" press=go
      button "Other" id="other"
{others}{calls}{PARTS}"#
    );
    let (plan, _) = lower_with_options(&source, None, crate::ComponentTier::Frames, options);
    (plan.component_uses.iter())
        .filter(|call| plan.str(plan.component_defs[call.def.0 as usize].name) == "MyBtn")
        .count()
}

fn web() -> crate::LowerOptions {
    crate::LowerOptions {
        web_target: true,
        ..Default::default()
    }
}

fn buttons<const N: usize>(ids: [&str; N]) -> String {
    let call = |id: &str| format!("      MyBtn(label=\"b\"{id}):\n        text \"b\"\n");
    ids.map(call).concat()
}

/// From eight calls on, the type pass leaves `Leaf` unexpanded.
const OTHERS: [usize; 4] = [0, 7, 8, 40];

#[test]
fn the_number_of_other_calls_does_not_decide_whether_an_id_is_shared() {
    let row = |body: &str| format!("      for i in [\"1\", \"2\"] key=i:\n        column:\n{body}");
    let indent = |calls: String| calls.replace("      MyBtn", "          MyBtn");
    let indent = |calls: String| indent(calls).replace("        text", "            text");
    let cases = [
        ("other", buttons(["", ""]), 2),
        ("other", buttons([", id=\"\"", ""]), 2),
        ("a", buttons([", id=\"a\"", ", id=\"b\""]), 2),
        ("a", buttons([", id=\"a\"", ""]), 2),
        ("live", buttons([", id=live", ", id=\"b\""]), 2),
        // The publisher refuses an `id` that an argument computes twice, in copies too.
        ("a", buttons([", id=`${\"a\"}`", ", id=`${\"a\"}`"]), 2),
        // Only the calls that repeat an `id` are copies.
        ("a", buttons([", id=\"a\"", ", id=\"a\"", "", ""]), 2),
        ("a", buttons([", id=\"other\"", ", id=\"b\"", ""]), 2),
        ("a", row(&indent(buttons([", id=\"a\"", "", ""]))), 2),
        ("a", row(&indent(buttons([", id=i", ", id=`b-${i}`"]))), 2),
    ];
    for (target, calls, expected) in &cases {
        for others in OTHERS {
            assert_eq!(
                shared(target, calls, others, web()),
                *expected,
                "{others} {calls}"
            );
        }
    }
}

/// A wrapper passes its prop on as the `id`, so its own calls decide.
#[test]
fn a_wrapper_shares_unless_its_call_repeats_an_id() {
    for (names, shares) in [(["a", "b"], true), (["a", "a"], false)] {
        let calls = names.map(|name| format!("      Named(name=\"{name}\")\n"));
        for others in OTHERS {
            let shared = shared("a", &calls.concat(), others, web());
            assert_eq!(shared > 0, shares, "{others} {names:?}");
        }
    }
}

/// The calls do not show the literal that a provider passes.
#[test]
fn an_injected_id_stays_inline() {
    let calls = "      Provided(name=\"one\")\n      Provided(name=\"two\")\n";
    for others in OTHERS {
        assert_eq!(shared("a", calls, others, web()), 0, "{others}");
    }
}

/// These hosts find the element when the command runs.
#[test]
fn a_repeated_id_shares_where_the_command_finds_it_at_run_time() {
    let calls = buttons([", id=\"a\"", ", id=\"a\""]);
    let mounted = crate::LowerOptions {
        web_mounted_references: true,
        ..web()
    };
    for options in [mounted, Default::default()] {
        assert_eq!(shared("a", &calls, 8, options), 2);
    }
}
