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
}
