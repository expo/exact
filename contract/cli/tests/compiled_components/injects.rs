use crate::compiled_components::{accepted, boot, Event};
use exact_kernel_style::Dimension;

#[test]
fn root_inject_default_reads_file_data_and_respects_action_parameters() {
    let src = r#"data initial: number = 12
component Word:
  inject:
    inset: number = initial
  state initial = 4
  state pad = inset
  action set(inset: number):
    pad = inset
  view:
    button "Word" press=set(initial) appearance="none" padding=pad
"#;
    let mut r = boot(contract::compile(src).unwrap()).unwrap();
    let id = r.roots()[0];
    assert_eq!(
        r.kernel().node(id).unwrap().style.padding_top,
        Dimension::Points(12.)
    );
    r.dispatch(id, Event::Press).unwrap();
    assert_eq!(
        r.kernel().node(id).unwrap().style.padding_top,
        Dimension::Points(4.)
    );
}

#[test]
fn inject_defaults_and_nearer_false_and_none_match_inline() {
    let src = r#"component App:
  provide:
    compact = false
  view:
    column:
      Word()
      CompactPane()
component CompactPane:
  provide:
    compact = true
    inset = some(20)
  view:
    Word()
    Inner()
component Inner:
  provide:
    compact = false
    inset = none
  view:
    Word()
component Word:
  inject:
    compact: bool = true
    inset: number? = some(12)
  state label = compact ? "Short" : "Word"
  view:
    text label padding=(compact ? 4 : ((inset ?? 0) > 0 ? 12 : 8))
preview "Standalone":
  Word()
"#;
    let (shared, inline) = accepted(src);
    assert_eq!(shared.component_def_frames.len(), 1);
    assert_eq!(shared.component_uses.len(), 3);
    for plan in [shared, inline] {
        let r = boot(plan).unwrap();
        let k = r.kernel();
        let words = k.node(k.roots()[0]).unwrap().children();
        assert_eq!(words.len(), 3);
        for (word, points) in words.into_iter().zip([12., 4., 8.]) {
            let s = k.node(word).unwrap().style;
            for side in [
                &s.padding_top,
                &s.padding_right,
                &s.padding_bottom,
                &s.padding_left,
            ] {
                assert_eq!(*side, Dimension::Points(points));
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("app.contract");
    let report = contract::verify_previews_path_json(&path, None, Some(src)).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    assert_eq!(report["previews"][0]["a11y_tree"][0]["label"], "Short");
}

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
