//! Drags of an element with `pan` and of a list row by its grip, without a host.
use super::*;

const PAN: &str = r#"component App:
  state x = 0
  state y = 0
  state rest = ""
  action move(dx: number, dy: number):
    x = x + dx
    y = y + dy
  action lift(vx: number, vy: number):
    rest = `${x} ${y} at ${vx} ${vy}`
  view:
    column:
      text `${x} ${y}` testId="at"
      text rest testId="rest"
      box width=40 height=40 pan=move panrelease=lift testId="corner"
      scroll height=100 width=100:
        box width=40 height=400 pan=move testId="in-scroll"
        box width=40 height=40 pan=move touch-action="none" testId="held"
"#;

#[test]
fn a_drag_pans_an_element_and_lifts_at_rest() {
    let suite = r#"test "pans":
  tap "corner" drag 12 -3
  expect text "at" == "12 -3"
  expect text "rest" == "12 -3 at 0 0"
  tap "held" drag 0 9
  expect text "at" == "12 6"
  tap "in-scroll" drag 5 0
  expect text "at" == "17 6"
"#;
    let outcome = run_fixture(PAN, suite);
    assert_eq!(outcome.text, "1 tests, 0 failed", "{:?}", outcome.findings);
}

/// What only a gesture recognizer can tell stays unknown.
#[test]
fn a_pan_that_a_host_must_judge_needs_one() {
    for step in [
        "tap \"in-scroll\" drag 0 9",
        "tap \"corner\" drag 12 0 from 1 1",
        "tap \"corner\" drag 12 0 hold 200",
    ] {
        let outcome = run_fixture(PAN, &format!("test \"host\":\n  {step}\n"));
        let unknown = &outcome.result["tests"][0]["unknown"];
        assert!(
            unknown
                .as_str()
                .is_some_and(|why| why.contains("needs a host")),
            "{step}: {unknown}"
        );
    }
}

/// A list of `style` whose action notes what it was given.
fn list(style: &str, rows: &str) -> String {
    format!(
        r#"component App:
  state rows = ["a", "b", "c", "d"]
  state moved = ""
  action move(item: string, before: string?):
    let next = match before {{ case some(b) => b, case none => "end" }}
    let rest = rows.filter(r => r != item)
    let at = match before {{ case some(b) => rest.indexOf(b), case none => rest.length }}
    moved = `${{item}} before ${{next}}`
    rows = rest.slice(0, at).concat([item]).concat(rest.slice(at, rest.length))
  view:
    column:
      text moved testId="moved"
      text rows.join("") testId="order"
      list id="rows" {style} reorderdrop=move:
{rows}"#
    )
}

const PLAIN: &str = r#"        for r in rows key=r:
          row height=44:
            box reorderFor="rows" testId=`grip-${r}` width=44 height=44 touch-action="none" aria-label="Move" aria-disabled=(r == "d")
            text r testId=`row-${r}`
"#;

const MOVES: &str = r#"test "up":
  tap "grip-c" drag to "row-a"
  expect text "moved" == "c before a"
  expect text "order" == "cabd"
test "down":
  tap "grip-a" drag to "row-b"
  expect text "moved" == "a before c"
  tap "grip-b" drag to "row-d"
  expect text "moved" == "b before end"
  expect text "order" == "acdb"
"#;

#[test]
fn a_grip_takes_its_row_to_the_place_of_another() {
    let section: String = std::iter::once("        section:\n".to_owned())
        .chain(PLAIN.lines().map(|line| format!("  {line}\n")))
        .collect();
    let tiles = PLAIN.replace("row height=44", "column width=100 height=100");
    for app in [
        list(
            "virtualized=true height=300 estimated-item-height=44",
            PLAIN,
        ),
        list("height=360 listStyle=\"inset-grouped\"", &section),
        list(
            "width=316 display=\"flex\" flex-wrap=\"wrap\" gap=8",
            &tiles,
        ),
    ] {
        let outcome = run_fixture(&app, MOVES);
        assert_eq!(
            outcome.text, "2 tests, 0 failed",
            "{app}\n{:?}",
            outcome.findings
        );
    }
}

#[test]
fn a_drop_that_moves_no_row_fails_the_step() {
    let app = list(
        "virtualized=true height=300 estimated-item-height=44",
        PLAIN,
    );
    for (step, why) in [
        (
            "tap \"grip-d\" drag to \"row-a\"",
            "must be an enabled handle",
        ),
        (
            "tap \"row-b\" drag to \"row-a\"",
            "must be an enabled handle",
        ),
        ("tap \"grip-b\" drag to \"row-b\"", "moved no row"),
        ("tap \"grip-b\" drag to \"order\"", "moved no row"),
        ("tap \"grip-b\" drag to \"row-z\"", "no place \"row-z\""),
    ] {
        let outcome = run_fixture(&app, &format!("test \"wrong\":\n  {step}\n"));
        let found = failures(&outcome);
        assert!(
            found[0].1.first().is_some_and(|f| f.contains(why)),
            "{step}: {found:?}"
        );
    }
}
