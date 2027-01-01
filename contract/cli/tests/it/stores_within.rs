//! Stores that use other stores, and what a place refuses of a store (LLP 1035.005.004).

use crate::folder::Folder;

/// The plan, with each name of `named` as it is by hand.
fn plan(source: &str, named: &[(&str, &str)]) -> String {
    let plan = contract::compile(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
    let mut plan = format!("{plan:#?}");
    for (store, hand) in named {
        plan = plan.replace(store, hand);
    }
    plan
}

fn same(store: &str, by_hand: &str, named: &[(&str, &str)]) {
    let (store, by_hand) = (plan(store, named), plan(by_hand, &[]));
    let differs = store.lines().zip(by_hand.lines()).find(|(a, b)| a != b);
    assert_eq!(differs, None);
    assert_eq!(store.len(), by_hand.len());
}

fn refused(source: &str) -> contract::CompileError {
    contract::compile(source).map_or_else(|e| e, |_| panic!("accepted:\n{source}"))
}

const SOURCES: &str = "source load(n: number) -> string:\n  url \"https://a.example/{n}\"\nsource save(n: number) -> string:\n  method \"POST\"\n  url \"https://a.example/{n}\"\n\n";
const SESSION: &str = "store Session:\n  state count = 1\n  resource user = load(count) as shape string else empty()\n  action up:\n    count = count + 1\n\n";
const CART: &str = "store Cart(n: number):\n  inject:\n    session: Session\n  state own = 0\n  derive total = own + session.count + n\n  derive waits = pending(session.user)\n  mutation sent as shape string refreshes session.user\n  action add:\n    own = own + 1\n    session.up()\n  action pay:\n    send sent = save(total)\n\n";
const SESSION_BY_HAND: &str = "  state count = 1\n  resource user = load(count) as shape string else empty()\n  action up:\n    count = count + 1\n  provide:\n    count\n    up\n    user\n    waiting = pending(user)\n";
const CART_BY_HAND: &str = "  inject:\n    count: number\n    up: action()\n    user: string\n    waiting: bool\n  state own = 0\n  derive total = own + count + N\n  derive waits = waiting\n  mutation sent as shape string refreshes user\n  action add:\n    own = own + 1\n    up()\n  action pay:\n    send sent = save(total)\n";

/// An app whose root has a session, and whose component with a cart stands where `shown` says.
fn cart(by_hand: bool, shown: &str) -> String {
    let (top, root, owner, dot) = match by_hand {
        true => (
            String::new(),
            SESSION_BY_HAND,
            CART_BY_HAND.replace('N', "id"),
            "",
        ),
        false => (
            format!("{SESSION}{CART}"),
            "  store session = Session()\n  provide:\n    session\n",
            "  store cart = Cart(id)\n".to_owned(),
            "cart.",
        ),
    };
    format!("{SOURCES}{top}component App:\n{root}  view:\n    column:\n{shown}\ncomponent Item:\n  props:\n    id: number\n{owner}  view:\n    column:\n      button `${{{dot}total}}` press={dot}add\n      button \"Pay\" press={dot}pay disabled={dot}waits\n")
}

const CART_NAMES: &[(&str, &str)] = &[
    ("session.user:pending", "waiting"),
    ("session.", ""),
    ("cart.", ""),
];

#[test]
fn a_store_takes_another_from_above_its_owner() {
    for shown in [
        "      Item(id=7)\n",
        "      if count > 1:\n        Item(id=7)\n",
        "      for n in [1, 2] key=n:\n        Item(id=n)\n",
    ] {
        let store = cart(false, &shown.replace("count", "session.count"));
        same(&store, &cart(true, shown), CART_NAMES);
    }
}

/// The store that is taken is the nearest one above the component that owns the other.
#[test]
fn a_store_does_not_take_one_from_its_owner() {
    let app = |owner: &str, more: &str| {
        format!("{SOURCES}{SESSION}{CART}component App:\n{owner}  view:\n    text \"x\"\n{more}")
    };
    let beside = refused(&app(
        "  store session = Session()\n  store cart = Cart(1)\n  provide:\n    session\n",
        "",
    ));
    assert_eq!(beside.id, "syntax-store-inject", "{beside}");
    assert!(
        beside
            .message
            .contains("takes from above `App`, and `App` has a store of that name"),
        "{beside}"
    );
    let alone = refused(&app("  store cart = Cart(1)\n", ""));
    assert_eq!(alone.id, "syntax-store-inject", "{alone}");
    assert!(
        alone
            .message
            .contains("`App` owns the store `cart`, which injects `session: Session`"),
        "{alone}"
    );
    // Two stores of one owner take the same one.
    let two = app("  store session = Session()\n  provide:\n    session\n", "")
        .replace("text \"x\"", "Two()");
    contract::compile(&format!("{two}\ncomponent Two:\n  store left = Cart(1)\n  store right = Cart(2)\n  inject:\n    session: Session\n  view:\n    text `${{left.total}} ${{right.total}} ${{session.count}}`\n")).unwrap();
    let other = two.replace(
        "component App",
        "store Other:\n  state count = 0\n\ncomponent App",
    );
    let clash = refused(&format!("{other}\ncomponent Two:\n  store left = Cart(1)\n  inject:\n    session: Other\n  view:\n    text `${{session.count}}`\n"));
    assert_eq!(clash.id, "syntax-store-inject", "{clash}");
    assert!(
        clash.message.contains("an inject of another store"),
        "{clash}"
    );
}

#[test]
fn a_store_that_needs_itself_is_refused_with_the_cycle() {
    let app = |stores: &str| {
        refused(&format!(
            "{stores}component App:\n  view:\n    text \"x\"\n"
        ))
    };
    for (stores, says) in [
        ("store A:\n  store a = A()\n\n", "`A` owns `A`, so"),
        (
            "store A:\n  store b = B()\n\nstore B:\n  store c = C()\n\nstore C:\n  store a = A()\n\n",
            "`A` owns `B` and `B` owns `C` and `C` owns `A`, so",
        ),
        (
            "store A:\n  store b = B()\n\nstore B:\n  inject:\n    a: A\n\n",
            "`A` owns `B` and `B` injects `A`, so",
        ),
        (
            "store A:\n  inject:\n    b: B\n\nstore B:\n  inject:\n    a: A\n\n",
            "`A` injects `B` and `B` injects `A`, so",
        ),
    ] {
        let error = app(stores);
        assert_eq!(error.id, "syntax-store-cycle", "{error}");
        assert!(error.message.starts_with(says), "{error}");
    }
}

/// A store in a store belongs to that one, and what it gets wrong is reported once.
#[test]
fn only_its_owner_reads_an_inner_store() {
    let app = |inner: &str, outer: &str, read: &str| {
        format!("store Inner(n: number):\n  state draft = n\n{inner}\nstore Desk:\n  store inner = Inner({outer})\n  derive shown = inner.draft\n\ncomponent App:\n  store desk = Desk()\n  view:\n    text `${{{read}}}`\n")
    };
    contract::compile(&app("", "1", "desk.shown")).unwrap();
    let reached = refused(&app("", "1", "desk.inner.draft"));
    assert_eq!(reached.id, "syntax-store-access", "{reached}");
    assert!(
        reached
            .message
            .contains("`desk.inner` is a store that only `desk` uses"),
        "{reached}"
    );
    let errors = |source: &str| {
        let errors = contract::check_path(Folder::app(&[("app.contract", source)]).as_ref());
        (errors.diagnostics.iter())
            .map(|e| format!("{} {}", e.error.id, e.error.span.line))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        errors(&app("  derive bad = nothing\n", "1", "desk.shown")),
        ["type-unknown-name 3"]
    );
    assert_eq!(
        errors(&app("", "\"a\"", "desk.shown")),
        ["type-store-argument 5"]
    );
}

/// What a place refuses of a store's member names the member and the line that put it there.
#[test]
fn a_refused_place_names_the_member_and_the_store_line() {
    let app = |members: &str, shown: &str, row: &str| {
        refused(&format!("{SOURCES}store Desk:\n{members}\ncomponent App:\n  state open = true\n  view:\n    column:\n{shown}\ncomponent Row:\n  store desk = Desk()\n  view:\n    {row}\n"))
    };
    let read = "  resource order = load(1) as shape string else empty()\n";
    let task = "  state n = 0\n  action tick:\n    n = n + 1\n  task beat mount:\n    every(1s, tick, wait=idle)\n";
    let row = "      for n in [1, 2] key=n:\n        Row()\n";
    for (members, shown, id, member) in [
        (
            "  state draft = \"\" persist\n",
            row,
            "type-persist-child",
            "desk.draft",
        ),
        (
            "  state draft = \"\" restore\n",
            row,
            "type-persist-child",
            "desk.draft",
        ),
        (
            read,
            "      for n in [1, 2] key=n:\n        if open:\n          Row()\n",
            "syntax-child-request-place",
            "desk.order",
        ),
        (
            "  state ns = [1]\n  resource order = load(n) for n in ns as shape string\n",
            "      Row()\n",
            "syntax-child-request-place",
            "desk.order",
        ),
        (task, row, "syntax-child-request-place", "desk.beat"),
    ] {
        let error = app(members, shown, "text \"x\"");
        assert_eq!(error.id, id, "{error}");
        let line = format!("`{member}` comes from the line `store desk = Desk(…)` in `Row`.");
        assert!(error.message.contains(&line), "{error}");
    }
}

const ORDER: &str = "  resource order = load(1) as shape string else empty()\n";

/// `refreshes desk.order` asks again as `refreshes order` does where `order` is given by hand.
#[test]
fn a_mutation_outside_a_store_refreshes_its_resource() {
    let app = |by_hand: bool, second: &str| {
        let order = ORDER.replace("empty()", second);
        let (store, owned, provide, inject, name) = match by_hand {
            true => (String::new(), order, "order", "order: string", "order"),
            false => (
                format!("store Desk:\n{order}\n"),
                "  store desk = Desk()\n".to_owned(),
                "desk",
                "desk: Desk",
                "desk.order",
            ),
        };
        let sends = format!(
            "  mutation sent as shape string refreshes {name}\n  action go:\n    send sent = save(2)\n"
        );
        format!("{SOURCES}{store}component App:\n{owned}{sends}  provide:\n    {provide}\n  view:\n    column:\n      button \"Go\" press=go\n      Reader()\n      Given(entries={name})\n\ncomponent Reader:\n  inject:\n    {inject}\n{sends}  view:\n    button {name} press=go\n\ncomponent Given(entries: string):\n  mutation sent as shape string refreshes entries\n  action go:\n    send sent = save(3)\n  view:\n    button entries press=go\n")
    };
    for second in ["empty()", "load(2)"] {
        same(&app(false, second), &app(true, second), &[("desk.", "")]);
    }
}

/// A store is held to what a launch can keep, also before anyone owns it.
#[test]
fn the_type_of_a_kept_state_is_checked_in_the_store() {
    let store = "enum Level = Low | High(value: number)\n\nstore Desk:\n  state level: Level = Level.Low persist\n\n";
    for owned in ["", "  store desk = Desk()\n"] {
        let error = refused(&format!(
            "{store}component App:\n{owned}  view:\n    text \"x\"\n"
        ));
        assert_eq!(error.id, "type-persist-type", "{error}");
    }
}
