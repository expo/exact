use super::{build, in_place, printed, shared, ITEM_ROUTES};

#[test]
fn repeated_pushes_share_the_checked_move_and_leave_the_stack_live() {
    let source = format!(
        r#"{ITEM_ROUTES}
fn next(history: Router, ids: string[]) -> Router =
  match ids.at(stack(history).length-1) {{
    case some(id) => push(history, path("item", id)),
    case none => history
  }}

component App:
  state ids = ["red", "blue"]
  action forward:
    let first = next(nav, ids)
    nav = next(first, ids)
  action more:
    ids = ids.concat(["green"])
  view:
    column:
      button "Forward" press=forward
      button "More" press=more
      text top(nav).url
"#
    );
    let html = build(&source).unwrap();
    let inline = in_place(&source).unwrap();
    assert_eq!(printed(&inline, "PathParameter:"), 2);
    assert_eq!(printed(&html, "PathParameter:"), 1);
    assert!(html.len() < inline.len());
}

#[test]
fn a_view_preview_does_not_count_as_a_second_push() {
    let source = format!(
        r#"{ITEM_ROUTES}
fn next(h: Router, id: string) -> Router = push(h, path("item", id))

component App:
  state id = "red"
  action open:
    nav = next(nav, id)
  view:
    column:
      button "Open" press=open
      text top(next(nav, id)).url
"#
    );
    let html = build(&source).unwrap();
    assert!(html == in_place(&source).unwrap());
}

#[test]
fn an_inline_push_leaves_the_inner_address_shared() {
    let source = format!(
        r#"{ITEM_ROUTES}
type Boxed = {{ n: number }}
fn address(id: string) -> string = path("item", id)
fn advance(history: Router, id: string, n: number) -> Router =
  push(history, n < 50 ? address(id) : address(`${{n}}`))

component App:
  state first = "one"
  state second = "two"
  state boxed = Boxed(n=12)
  action open:
    nav = advance(nav, first, boxed.n)
  action next:
    nav = advance(nav, second, boxed.n)
  action more:
    nav = advance(nav, first, 17)
  view:
    column:
      text top(nav).url testId="url"
      button "Open" press=open
      button "Next" press=next
      button "More" press=more
"#
    );
    let html = build(&source).unwrap();
    assert_eq!(printed(&html, "PathParameter:"), 1);
    assert!(html.len() < in_place(&source).unwrap().len());
}

#[test]
fn an_inline_wrapper_can_start_with_a_shared_address() {
    let source = format!(
        r#"{ITEM_ROUTES}
fn address(id: string) -> string = path("item", id)
fn pair(id: string, other: string) -> string = address(id) + path("item", other)

component App:
  state id = "book"
  state n = 1e21
  state label = ""
  action show:
    label = address(id) + address(id) + pair(id, id) + pair(id, id) + pair(id, `${{n}}`)
    n = n + 1
  action edit(value: string):
    id = value
  view:
    column:
      input value=id input=edit aria-label="Id"
      button "Show" press=show
      text label testId="label"
"#
    );
    let html = build(&source).unwrap();
    assert!(html.contains(".replace('+','%2B')"));
    assert_eq!(printed(&html, "PathParameter:"), 2);
}

#[test]
fn pushes_share_only_calls_with_the_same_list_budget() {
    let source = format!(
        r#"{ITEM_ROUTES}
fn next(h: Router, parts: string[]) -> Router = push(h, path("item", parts.join("-")))

component App:
  state parts = ["red", "blue"]
  action open:
    nav = next(nav, parts)
  action extend:
    let longer = parts.concat(["green"])
    nav = next(nav, longer)
    parts = longer
  view:
    column:
      button "Open" press=open
      button "Extend" press=extend
      text top(nav).url
"#
    );
    let html = build(&source).unwrap();
    let inline = in_place(&source).unwrap();
    assert!(html == inline);

    let twice = source.replace("next(nav, longer)", "next(next(nav, parts), longer)");
    let html = build(&twice).unwrap();
    assert_eq!(shared(&html).len(), 1);
    assert_eq!(printed(&html, "PathParameter:"), 2);
    assert!(html.len() < in_place(&twice).unwrap().len());
}
