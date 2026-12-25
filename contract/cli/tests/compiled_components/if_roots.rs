//! A component whose root is an `if` keeps one body, and each use shows the arm of its props.

use super::bare_actions::shares_alike;
use super::{assert_both_refused, compile_both_source};

const CARDS: &str = r#"component App:
  state on = true
  state wide = 1
  state items = ["a", "b"]
  state log = ""
  action flip:
    on = !on
  action grow:
    wide = wide + 1
    items = items.concat(["c"])
  action pick(id: string):
    log = `${log}${id}`
  view:
    column:
      text log
      button "Flip" press=flip testId="flip"
      button "Grow" press=grow testId="grow"
      Card(title="A", on=on, wide=wide, pick=pick)
      Card(title="B", on=!on, wide=wide, pick=pick)
      row gap=4:
        text "before"
        Card(title="C", on=on, wide=3, pick=pick)
        text "after"
      for item in items key=item:
        Card(title=item, on=on, wide=wide, pick=pick)
      if on:
        Card(title="D", on=wide > 1, wide=wide, pick=pick)
component Card(title: string, on: bool, wide: number, pick: action(string)):
  state taps = 0
  action tap:
    taps = taps + 1
    pick(title)
  view:
    if on:
      column padding=12:
        button press=tap testId=`tap-${title}` appearance="none":
          text `${title}${taps}`
        text title aria-label=title
    elif wide > 2:
      row padding=wide:
        text `${title}${taps}`
"#;

const STEPS: &str = r#"test "each arm":
  tap "tap-A"
  tap "tap-A"
  tap "tap-b"
  tap "flip"
  tap "tap-B"
  tap "grow"
  tap "tap-B"
  tap "grow"
  tap "flip"
  tap "tap-A"
  tap "tap-D"
"#;

#[test]
fn an_if_at_the_root_shares_one_body() {
    shares_alike("cards", &format!("{CARDS}{STEPS}"), &[("Card", 5)]);
    shares_alike("every press", CARDS, &[("Card", 5)]);
}

/// A refusal of the argument of one call or of an arm reads as it does with the calls expanded.
#[test]
fn an_arm_is_refused_as_in_an_expanded_call() {
    for (id, size, arm) in [
        ("lower-attr-value", -3, "column padding=size"),
        ("lower-animation-name", 3, "column animation=\"missing 1s\""),
    ] {
        let source = format!(
            r#"component App:
  state on = true
  view:
    column:
      Card(on=on, size=1)
      Card(on=!on, size=2)
      Card(on=on, size=4)
      Card(on=on, size={size})
component Card(on: bool, size: number):
  view:
    if on:
      {arm}:
        text `${{size}}`
    else:
      text "off"
"#
        );
        assert_both_refused(compile_both_source(&source).unwrap(), id);
    }
}
