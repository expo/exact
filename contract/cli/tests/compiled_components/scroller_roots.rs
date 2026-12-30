//! A component whose root is a `list` or a `scroll`, or an `if` with one in an arm.

use super::bare_actions::{shares_alike, uses};
use super::framed_bodies::lowered_for;
use super::{accepted, assert_both_refused, compare, compile_both_source, Outcome};

const LISTS: &str = r#"component App:
  state end = false
  state items = ["x", "y"]
  state log = ""
  action flip:
    end = !end
  action add:
    items = items.concat([`n${items.length}`])
  action pick(id: string):
    log = `${log}${id} `
  view:
    column:
      text log
      button "Flip" press=flip testId="flip"
      button "Add" press=add testId="add"
      Rows(id="a", items=items, end=end, pick=pick)
      Rows(id="b", items=["x"], end=!end, pick=pick)
      row:
        Rows(id="c", items=items, end=end, pick=pick)
      for id in ["d", "e"] key=id:
        Rows(id=id, items=items, end=end, pick=pick)
component Rows(id: string, items: string[], end: bool, pick: action(string)):
  state picked = ""
  action choose(item: string):
    picked = item
    pick(`${id}-${item}`)
  view:
VIEW
"#;

const LIST: &str = r#"    list id=id height=120 STYLE:
      for item in items key=item:
        button press=choose(item) testId=`${id}-${item}` appearance="none":
          text `${item}${picked === item ? "!" : ""}`
"#;

const STEPS: &str = r#"test "rows and arms":
  tap "a-y"
  tap "c-x"
  tap "add"
  tap "a-n2"
  tap "d-n2"
  tap "flip"
  tap "b-x"
  tap "a-x"
  tap "add"
  tap "flip"
  tap "e-n3"
"#;

fn lists(view: &str) -> String {
    let view = view.replace("===", "==");
    LISTS.replace("VIEW\n", view.trim_end_matches('\n'))
}

/// `view` one level deeper, as the arm of an `if`.
fn arm(view: &str) -> String {
    view.lines().map(|line| format!("  {line}\n")).collect()
}

#[test]
fn a_list_at_the_root_shares_one_body() {
    for style in ["listStyle=\"none\"", ""] {
        let view = LIST
            .replace(" STYLE", &format!(" {style}"))
            .replace(" :", ":");
        let source = format!("{}\n{STEPS}", lists(&view));
        shares_alike(style, &source, &[("Rows", 4)]);
    }
}

#[test]
fn an_if_with_a_scroller_in_each_arm_shares_one_body() {
    let list = LIST.replace("STYLE", "listStyle=\"none\"");
    let scroll = "    scroll max-height=90:\n      column:\n".to_owned()
        + &arm(list.split_once('\n').unwrap().1);
    let view = format!("    if end:\n{}    else:\n{}", arm(&scroll), arm(&list));
    let source = format!("{}\n{STEPS}", lists(&view));
    shares_alike("arms", &source, &[("Rows", 4)]);
}

/// Each of these lowers by what is around the call, or by what the call gives.
#[test]
fn a_scroller_that_reads_its_place_stays_inline() {
    let page = |calls: &str, props: &str, view: &str| {
        format!(
            "component App:\n  view:\n    column height=400:\n{calls}component Box({props}):\n  view:\n{view}"
        )
    };
    let two = "      Box(n=1)\n      Box(n=2)\n";
    for (name, calls, view) in [
        (
            "bounded by the page",
            two,
            "    scroll flex=\"0 1 auto\" min-height=0:\n      text `${n}`\n",
        ),
        ("bounded by the call", two, "    scroll flex=n:\n      text `${n}`\n"),
        (
            "a window of rows",
            two,
            "    list virtualized=true height=90:\n      for i in [n] key=i:\n        text `${i}`\n",
        ),
        (
            "a grouped list",
            two,
            "    list listStyle=\"inset-grouped\" height=90:\n      section:\n        text `${n}`\n",
        ),
        (
            "a safe area around the call",
            "      column -exact-safe-area-ignore=\"container\":\n        Box(n=1)\n        Box(n=2)\n",
            "    list height=90:\n      text `${n}`\n",
        ),
    ] {
        let source = page(calls, "n: number", view);
        let (shared, inline) = accepted(&source);
        assert!(shared.component_uses.is_empty(), "{name}: {:?}", uses(&shared));
        assert_eq!(shared.encode(), inline.encode(), "{name}");
    }
    let children = r#"component App:
  view:
    column:
      Box():
        text "a"
      Box():
        text "b"
component Box:
  slot
  view:
    list height=90:
      children
"#;
    assert!(accepted(children).0.component_uses.is_empty());
}

#[test]
fn an_unbounded_scroll_is_refused_as_in_an_expanded_call() {
    let source = r#"component App:
  view:
    column:
      Box(n=1)
      Box(n=2)
component Box(n: number):
  view:
    scroll:
      text `${n}`
"#;
    assert_both_refused(
        compile_both_source(source).unwrap(),
        "lower-scroll-unbounded",
    );
}

/// A page with four calls of a component that draws its `children`. The body has a place of its
/// own for boxes that leave the flow, as every shared scroller with `children` has.
fn boxes(body: &str, children: &str) -> String {
    let nest = |text: &str, by: usize| -> String {
        (text
            .lines()
            .map(|line| format!("{}{line}\n", " ".repeat(by))))
        .collect()
    };
    format!(
        r#"component App:
  state end = false
  state items = ["x", "y"]
  state log = ""
  action flip:
    end = !end
  action add:
    items = items.concat([`n${{items.length}}`])
  action pick(id: string):
    log = `${{log}}${{id}} `
  view:
    column:
      text log
      button "Flip" press=flip testId="flip"
      button "Add" press=add testId="add"
      Box(id="a", end=end, more=pick("a")):
{first}      Box(id="b", end=!end, more=pick("b")):
        text "b"
      Box(id="c", more=pick("c")):
        text "c"
      Box(id="d", end=true, more=pick("d")):
        text "d"
component Row(name: string, pick: action(string)):
  state taps = 0
  action tap:
    taps = taps + 1
    pick(name)
  view:
    button press=tap testId=name appearance="none":
      text `${{name}}${{taps}}`
component Box:
  props:
    id: string
    end: bool = false
    more: action
  slot
{seen}  view:
{body}test "rows and arms":
  tap "x"
  tap "add"
  tap "n2"
  tap "flip"
  tap "y"
  tap "add"
  tap "n3"
"#,
        seen = if body.contains("=seen") { SEEN } else { "" },
        first = nest(children, 8),
        body = nest(body, 4),
    )
}

const ROWS: &str = "for item in items key=item:\n  Row(name=item, pick=pick)";
const PLAIN: &str =
    "for item in items key=item:\n  button item press=pick(item) testId=item appearance=\"none\"";
const SEEN: &str =
    "  action seen(e: IntersectionObserverEntry):\n    if e.isIntersecting:\n      more()\n";
const VIRTUALIZER: &str = "\
if end:
  list id=id height=90 position=\"relative\" scrollFollowEnd=true:
    view height=1 intersect=seen
    children
else:
  list id=id height=90 position=\"relative\":
    children
    view height=1 intersect=seen";

/// The web shares a body whose scroller holds the `children` of each call. A native host reads
/// the list of a row from the plan, so its calls stay inline.
#[test]
fn children_in_a_scroller_share_its_body_on_the_web() {
    let list = "list id=id height=90 position=\"relative\" LOOK:\n  children";
    let scroll = "scroll max-height=90 position=\"relative\":\n  column:\n    children";
    let own = VIRTUALIZER.replace("id=id", "id=id listStyle=\"none\"");
    let shared_rows = format!("{ROWS}\nRow(name=\"z\", pick=pick)");
    for (body, children, calls, rows) in [
        (VIRTUALIZER, PLAIN, 4, 0),
        (&own, &shared_rows, 4, 2),
        // A row of the platform's list stays inline, and one that owns state keeps its call inline.
        (&list.replace(" LOOK", ""), PLAIN, 4, 0),
        (&list.replace(" LOOK", ""), ROWS, 3, 0),
        (
            &list.replace("LOOK", "listStyle=\"none\""),
            &shared_rows,
            4,
            2,
        ),
        (scroll, &shared_rows, 4, 2),
    ] {
        let source = boxes(body, children);
        let (shared, inline) = lowered_for(&source, true);
        let mut expected = vec![("Box", calls), ("Row", rows)];
        expected.retain(|(_, count)| *count > 0);
        assert_eq!(uses(&shared), expected, "{body}");
        let tests = contract_syntax::parse(&source).unwrap().tests;
        let plans = (Outcome::Accepted(shared), Outcome::Accepted(inline));
        // Equal plans compare no presses.
        let compared = compare(body, plans, &tests).unwrap();
        assert_eq!(compared > 0, calls + rows > 0, "{body}");
        let native = lowered_for(&source, false).0;
        assert!(
            uses(&native).iter().all(|(name, _)| *name != "Box"),
            "{body}"
        );
    }
}

/// Each call here has a row that its list reads, or a list that reads what is around it.
#[test]
fn a_call_whose_children_and_scroller_read_each_other_stays_inline() {
    let list = "list id=id height=90 position=\"relative\":\n  children";
    let scroll = "scroll max-height=90 position=\"relative\":\n  children";
    let windowed = "list virtualized=true display=\"block\" max-height=\"none\" estimated-item-height=20:\n  for item in items key=item:\n    text item";
    let section = "section:\n  for item in items key=item:\n    text item";
    let delete = "for item in items key=item:\n  row delete=pick(item):\n    text item";
    for (body, children, shared) in [
        (list, section, 3),
        (list, delete, 3),
        (scroll, delete, 3),
        (scroll, windowed, 3),
        (scroll, "Feed(items=items)\nFeed(items=items)", 3),
        (scroll, "scroll height=40:\n  text \"in\"", 4),
        // The children are rows in one arm and not in the other.
        (
            "if end:\n  list height=90:\n    children\nelse:\n  column:\n    children",
            ROWS,
            0,
        ),
        (
            "scroll max-height=90 -exact-max-zoom=4:\n  children",
            "text \"one\"",
            0,
        ),
    ] {
        let mut source = boxes(body, children);
        source.truncate(source.find("test \"").unwrap());
        if children.contains("Feed") {
            source += &format!(
                "component Feed(items: string[]):\n  view:\n    {}\n",
                windowed.replace('\n', "\n    ")
            );
        }
        let (plan, inline) = lowered_for(&source, true);
        let calls = uses(&plan)
            .iter()
            .find(|(name, _)| *name == "Box")
            .map_or(0, |(_, n)| *n);
        assert_eq!(calls, shared, "{body}\n{children}");
        compare(
            children,
            (Outcome::Accepted(plan), Outcome::Accepted(inline)),
            &[],
        )
        .unwrap();
    }
}

/// What a shared and an inline web build of `source` refuse.
fn refusals(source: &str) -> [Option<Vec<(String, String, contract_syntax::Span)>>; 2] {
    let file = contract_syntax::parse(source.split("test \"").next().unwrap()).unwrap();
    let checked = contract_types::check(&file, contract_lower::tags::style).unwrap();
    let analysis = contract_analyze::check(&checked).unwrap();
    [
        contract_lower::ComponentTier::Frames,
        contract_lower::ComponentTier::Inline,
    ]
    .map(|tier| {
        let mut options = contract_lower::LowerOptions::default();
        options.web_target = true;
        let profile = contract_lower::Profile::default();
        contract_lower::lower_all_with_options(
            &checked, &analysis, None, false, profile, None, tier, options, None,
        )
        .err()
        .map(|errors| {
            errors
                .into_iter()
                .map(|e| (e.id.to_string(), e.message, e.span))
                .collect()
        })
    })
}

/// `Outer` has no list of its own: one arm hands its `children` to the list of `Inner`. Both forms
/// lower the children by the checks of a row, so they refuse and draw the same.
#[test]
fn children_that_are_rows_through_a_component_in_one_arm_share_its_body() {
    let page = |child: &str| {
        format!(
            r#"component App:
  state end = false
  state taps = 0
  action flip:
    end = !end
  action tap:
    taps = taps + 1
  view:
    column:
      text `${{taps}}`
      button "Flip" press=flip
      Outer(end=end):
        {child}
      Outer(end=!end):
        text "b"
      Outer(end=false):
        {child}
      Inner():
        text "d"
      Inner():
        text "e"
component Outer(end: bool):
  slot
  view:
    column:
      if end:
        Inner():
          children
      else:
        column:
          children
component Inner:
  slot
  view:
    list height=90:
      children
"#
        )
    };
    let source = page("button \"a\" press=tap");
    let (shared, inline) = lowered_for(&source, true);
    assert_eq!(uses(&shared), [("Inner", 3), ("Outer", 3)]);
    let plans = (Outcome::Accepted(shared), Outcome::Accepted(inline));
    assert!(compare("forwarded", plans, &[]).unwrap() > 0);
    let hover = "view aria-label=\"a\" role=\"group\":\n          :hover:\n            background-color=\"red\"";
    let [shared, inline] = refusals(&page(hover));
    assert_eq!(shared, inline);
    assert!(shared.is_some());
}

/// A row of the platform's list takes no hover look of its own, also through a call.
#[test]
fn a_row_among_children_is_a_row_of_the_list() {
    let row = "for item in items key=item:\n  view aria-label=item role=\"group\":\n    :hover:\n      background-color=\"red\"";
    let refused = |look: &str| refusals(&boxes(&format!("list height=90{look}:\n  children"), row));
    let [shared, inline] = refused("");
    assert_eq!(shared, inline);
    assert!(shared.is_some());
    assert_eq!(refused(" listStyle=\"none\""), [None, None]);
}

/// The element around `children` in the component is their parent, not the one around the call.
#[test]
fn children_lower_by_the_element_that_holds_them() {
    let legend = "legend:\n  text \"one\"";
    let search = "input type=\"search\" aria-label=\"find\" hidesNavigationBar=true";
    let scroll = "scroll max-height=90:\n  children";
    for (body, around, children, accepted) in [
        (scroll, "fieldset", legend, false),
        (
            "scroll max-height=90:\n  column:\n    children",
            "fieldset",
            legend,
            false,
        ),
        (
            "list height=90 listStyle=\"none\":\n  children",
            "fieldset",
            legend,
            false,
        ),
        (
            "if end:\n  scroll max-height=90:\n    children\nelse:\n  column:\n    children",
            "fieldset",
            legend,
            false,
        ),
        (
            "scroll max-height=90:\n  fieldset:\n    children",
            "column",
            legend,
            true,
        ),
        (scroll, "header", search, false),
        (scroll, "header", "text \"one\"", true),
    ] {
        let mut source = boxes(body, children);
        let from = source.find("      Box(id=\"a\"").unwrap();
        let to = source.find("      Box(id=\"b\"").unwrap();
        let call = source[from..to].replace("\n      ", "\n        ");
        source.replace_range(from..to, &format!("      {around}:\n  {call}"));
        let [shared, inline] = refusals(&source);
        assert_eq!(shared, inline, "{body}\n{around}");
        assert_eq!(shared.is_none(), accepted, "{body}\n{around}");
    }
}

/// A route finds its scroller by id, and a grouped list in a route gives it its ground.
#[test]
fn the_scroller_of_a_route_stays_in_the_route() {
    let page = |route: &str, beside: &str| {
        format!(
            r#"routes nav:
  home "/":
    item "/item"
component App:
  view:
    main navigationKey=`${{top(nav).id}}`:
      for e in stack(nav) key=e.id:
        column navigationKey=`${{e.id}}`{route}:
          Box(id="feed")
          Box(id="more")
{beside}component Box(id: string):
  view:
    list id=id height=90:
      text id
"#
        )
    };
    let grouped = "          column:\n            column:\n              list listStyle=\"inset-grouped\":\n                section:\n                  text \"x\"\n";
    for (route, beside, shared) in [
        ("", "", 2),
        (" navigationScroll=\"feed\"", "", 0),
        (" -exact-safe-area-ignore=\"container\"", "", 0),
        ("", grouped, 0),
    ] {
        let source = page(route, beside);
        let (plan, _) = accepted(&source);
        assert_eq!(plan.component_uses.len(), shared, "{route}{beside}");
        if shared > 0 {
            shares_alike("route", &source, &[("Box", shared)]);
        }
    }
}

/// A stateless child with an unbounded `scroll` depends on an enclosing caller's height
/// bound (e.g. `App`'s `column height=600`), so it must not be copied into a framed parent
/// body; truly unbounded nested callers still refuse with `lower-scroll-unbounded` matching
/// inline, while a self-bounded child scroller (`scroll height=120`) still shares cleanly.
#[test]
fn copied_child_scroll_preserves_caller_bound_refuses_unbounded_and_shares_self_bounded() {
    let make = |app_col: &str, child_scroll: &str| {
        format!(
            r#"component App:
  view:
    {app_col}:
      Card(v="a")
      Card(v="b")
component Card(v: string):
  view:
    column min-height=0:
      text "card"
      Note(v=v)
component Note(v: string):
  view:
    column min-height=0 role="note":
      {child_scroll}:
        text v
"#
        )
    };
    // 1. Bounded by `App` (`column height=600`): `Note` stays out of `copied`, `Card` expands
    //    so `scroll` inherits `App`'s height bound with exact shared-vs-inline parity.
    let bounded = make("column height=600", "scroll");
    let pair = super::compile_both_source(&bounded).unwrap();
    let super::Outcome::Accepted(ref shared) = pair.0 else {
        panic!("App height=600 must bound nested scroll");
    };
    assert!(
        shared.component_uses.is_empty(),
        "unbounded child scroll keeps caller inline"
    );
    super::compare("caller-bounded child scroll", pair, &[]).unwrap();

    // 2. Truly unbounded (`App` has no height bound): both shared and inline refuse identically.
    let unbounded = make("column", "scroll");
    let pair_u = super::compile_both_source(&unbounded).unwrap();
    assert!(
        matches!(
            &pair_u,
            (super::Outcome::Refused(a), super::Outcome::Refused(b)) if a == "lower-scroll-unbounded" && a == b
        ),
        "truly unbounded nested scroll must refuse identically: {pair_u:?}"
    );

    // 3. Self-bounded child (`scroll height=120`): `Note` is bounded anywhere, so `Card`
    //    shares cleanly across both callers with exact runtime parity.
    let self_bounded = make("column", "scroll height=120");
    let pair_s = super::compile_both_source(&self_bounded).unwrap();
    let super::Outcome::Accepted(ref shared_s) = pair_s.0 else {
        panic!("self-bounded child scroll must compile");
    };
    assert!(
        !shared_s.component_uses.is_empty(),
        "self-bounded child scroll stays shareable"
    );
    super::compare("self-bounded child scroll", pair_s, &[]).unwrap();
}
