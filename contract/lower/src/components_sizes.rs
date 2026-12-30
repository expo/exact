use super::{designed, lower_with_census};

#[test]
fn control_size_at_each_call_and_around_children() {
    use crate::ComponentTier::{Defs, Frames, Inline};
    use exact_plan::{BindingKind, Opcode, StrId};
    let edit = r#"component Edit:
  view:
    button "Edit"
"#;
    let wrapper = r#"component Wrap:
  slot
  view:
    row -exact-control-size="mini":
      children
"#;
    let different = r#"    column:
      row -exact-control-size="mini":
        Edit()
      row -exact-control-size="large":
        Edit()
"#;
    let same = "    row class=Compact:\n      Edit()\n      Edit()\n";
    let children = r#"    column:
      Wrap():
        button "A"
      Wrap():
        button "B"
"#;
    for tier in [Inline, Defs, Frames] {
        for (calls, body, expected) in [
            (different, edit, ["mini", "large"]),
            (same, edit, ["mini", "mini"]),
            (children, wrapper, ["mini", "mini"]),
        ] {
            let source = format!(
                r#"style Compact:
  -exact-control-size="mini"
component App:
  view:
{calls}{body}"#
            );
            let plan = lower_with_census(&source, None, tier, false).0;
            let sizes: Vec<_> = plan
                .bindings
                .iter()
                .filter(|b| {
                    b.kind == BindingKind::Style
                        && b.id == exact_kernel_style::StyleId::ControlSize as u16
                })
                .map(|b| {
                    let mut reader = exact_plan::bytes::Reader::new(plan.code(b.expr));
                    assert_eq!(Opcode::from_wire(reader.u8().unwrap()), Some(Opcode::Str));
                    plan.str(StrId(reader.u32().unwrap()))
                })
                .collect();
            assert_eq!(sizes, expected, "{tier:?} {calls}");
        }
    }
}

#[test]
fn control_size_lint_accepts_ordered_ranges() {
    let file = designed(
        "component App:\n  view:\n    button \"A\" -exact-control-size=\"small regular\"\n",
        None,
    );
    let errors = crate::lint(&file);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
<<<<<<< HEAD
fn ios_radio_control_size_minimum() {
    let mut reserved = Vec::new();
    for (group, button, caption) in [
        ("row", "", "text item"),
        ("row appearance=\"none\"", "", "text item"),
        ("row aria-orientation=\"vertical\"", "", "text item"),
        ("column", "", "text item"),
        ("row", "aria-label=item", "image \"symbol:star\""),
        ("row", "height=36", "text item"),
        ("row", "min-height=36", "text item"),
    ] {
        let source = format!(
            r#"component App:
  view:
    {group} role="radiogroup" -exact-control-size="large":
      for item in ["Read", "Write"] key=item:
        button role="radio" {button} aria-checked=(item == "Write"):
          {caption}
"#
        );
        let options = crate::LowerOptions {
            ios_target: true,
            ..Default::default()
        };
        let plan =
            super::lower_with_options(&source, None, crate::ComponentTier::Inline, options).0;
        if plan.bindings.iter().any(|b| {
            !b.written
                && b.kind == exact_plan::BindingKind::Style
                && b.id == exact_kernel_style::StyleId::MinHeight as u16
        }) {
            reserved.push((group, button, caption));
        }
    }
    assert_eq!(reserved, [("row", "", "text item")]);
}

#[test]
fn row_sizes_both_toggles_and_menu() {
    let source = r#"component App:
  state sound = true
  state repeatAudio = false
  state rate = "normal"
  view:
    row -exact-control-size="small":
      input type="checkbox" switch bind=sound aria-label="Sound"
      input type="checkbox" bind=repeatAudio aria-label="Repeat"
      select bind=rate aria-label="Speed":
        option "Normal" value="normal"
        option "Slow" value="slow"
"#;
    let plan = lower_with_census(source, None, crate::ComponentTier::Inline, false).0;
    assert_eq!(
        plan.bindings
            .iter()
            .filter(|b| b.kind == exact_plan::BindingKind::Style
                && b.id == exact_kernel_style::StyleId::ControlSize as u16)
            .count(),
        3
    );
>>>>>>> origin/main
}
