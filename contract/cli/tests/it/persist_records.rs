//! Saved records keep readable fields across an update and its rollback.
use exact_plan::{SlotsId, Value};
use exact_plan_observe::{restore, restore_state, save};

const APP: &str = r#"type Cell = {
  letter: string,
  by: option<string>,
}
type Game = {
  title: string,
  cells: Cell[4],
}
component App:
  state games: Game[4] = [] persist
  view:
    text `${games.length}`
"#;

/// What the state `games` of `source` starts from when a launch finds `text`.
fn read(source: &str, text: &str) -> Option<Value> {
    let plan = contract::compile(source).unwrap_or_else(|e| panic!("{e:?}"));
    restore(&plan, plan.slot(SlotsId(0)).ty, text.as_bytes())
}

#[test]
fn a_kept_list_of_records_keeps_readable_fields() {
    let cell = |by| Value::Record(vec![Value::str("\"é"), Value::Option(by)].into());
    let cells = vec![cell(Some(Value::str("a").into())), cell(None)];
    let game = Value::Record(vec![Value::str("g1"), Value::List(cells.into())].into());
    let games = Value::List(vec![game].into());
    let plan = contract::compile(APP).unwrap();
    let text = save(&plan, plan.slot(SlotsId(0)).ty, &games).unwrap();
    assert_eq!(read(APP, &text), Some(games.clone()));

    // A tighter bound that the value still meets keeps it, and one it breaks does not.
    assert_eq!(read(&APP.replace("Cell[4]", "Cell[2]"), &text), Some(games));
    for (from, to) in [
        ("title: string", "name: string"),
        ("title: string", "title: number"),
        (
            "  title: string,\n",
            "  title: string,\n  seconds: number,\n",
        ),
        // Both fields take the other's value, so only their names tell.
        (
            "  letter: string,\n  by: option<string>,",
            "  by: string,\n  letter: option<string>,",
        ),
        ("Cell[4]", "Cell[1]"),
        ("Game[4] = []", "string[] = []"),
        ("Game[4] = []", "Cell[] = []"),
    ] {
        assert_eq!(read(&APP.replace(from, to), &text), None, "{to}");
    }
    // Text cut short, or kept with no shape.
    assert_eq!(read(APP, &text[..text.len() - 1]), None);
    assert_eq!(read(APP, r#"[["g1",[]]]"#), None);
}

#[test]
fn a_host_hears_which_state_did_not_take_its_kept_text_and_nothing_of_the_text() {
    let read = |source: &str, text: &str| {
        let (plan, mut said) = (contract::compile(source).unwrap(), Vec::new());
        let value = restore_state(&plan, SlotsId(0), text.as_bytes(), |why| {
            said.push(why.to_owned())
        });
        (value, said)
    };
    let kept = Value::List(vec![].into());
    let plan = contract::compile(APP).unwrap();
    let text = save(&plan, plan.slot(SlotsId(0)).ty, &kept).unwrap();
    assert_eq!(read(APP, &text), (Some(kept), vec![]));
    let why = "Exact did not read games, so the state starts from its declared value. What was saved is too long or does not fit the state's type.";
    let other = APP.replace("title: string", "name: string");
    let long = format!("\"{}\"", "Private".repeat(40_000));
    for (source, text) in [(&other[..], &text[..]), (APP, "Private"), (APP, &long)] {
        assert_eq!(read(source, text), (None, vec![why.to_owned()]));
    }
}

#[test]
fn a_cart_keeps_its_items_through_an_added_default_and_rollback() {
    let before = "type Item = { id: number, title: string }\ncomponent App:\n  state cart: Item[5] = [] persist\n  view:\n    text cart.length.toString()\n";
    let after = before.replace("title: string", "title: string, rating: number = 4");
    let compile = |text: &str| {
        let plan = contract::compile(text).unwrap();
        exact_plan::Plan::decode(&plan.encode()).unwrap()
    };
    let old = compile(before);
    let new = compile(&after);
    let old_ty = old.slot(SlotsId(0)).ty;
    let new_ty = new.slot(SlotsId(0)).ty;
    let cart = Value::list(vec![Value::record(vec![
        Value::Number(7.0),
        Value::str("Tea"),
    ])]);
    let kept = save(&old, old_ty, &cart).unwrap();
    let updated = restore(&new, new_ty, kept.as_bytes()).unwrap();
    assert_eq!(
        updated,
        Value::list(vec![Value::record(vec![
            Value::Number(7.0),
            Value::str("Tea"),
            Value::Number(4.0)
        ])])
    );
    let kept = save(&new, new_ty, &updated).unwrap();
    assert_eq!(restore(&old, old_ty, kept.as_bytes()), Some(cart));
    exact_plan_observe::check_persisted_pair(&old, &new).unwrap();
}
