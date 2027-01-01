//! What holds for a store as it does for its members by hand (LLP 1035.005.004).

use crate::folder::Folder;

const SOURCE: &str = "source fetch(n: number) -> string:\n  url \"https://a.example/{n}\"\nsource pages(n: number, after: string) -> Page:\n  url \"https://a.example/{n}?after={after}\"\ntype Page = { text: string, next: string?, size: number }\nfn half(n: number where 0..10) -> number = n / 2\n\n";

/// A `where` holds for each part of a resource, in a component and in a store that nobody owns.
#[test]
fn every_part_of_a_resource_is_held_to_a_where() {
    let screen = "component App:\n  view:\n    text \"x\"\n\n";
    let app = |members: &str| {
        let by_hand = format!("{SOURCE}component App:\n{members}  view:\n    text \"x\"\n");
        let store = format!("{SOURCE}{screen}store Desk:\n{members}");
        [by_hand, store].map(|source| contract::compile(&source).map(|_| source))
    };
    let count = "  state n = 0\n  state ns: number[] = [1]\n";
    let shape = "as shape string else empty()";
    let paged = |arg: &str, next: &str| {
        format!("resource r = pages({arg}, cursor ?? \"\")\n    pages cursor: string\n    next page => {next}\n    limit 3")
    };
    for (resource, id) in [
        (format!("resource r = fetch(half(11)) {shape}"), "violated"),
        (format!("resource r = fetch(half(n)) {shape}"), "unproved"),
        (
            format!("resource r = fetch(1) when half(11) > 2 {shape}"),
            "violated",
        ),
        (
            format!("resource r = fetch(half(11)) for m in ns as shape string"),
            "violated",
        ),
        (
            format!("resource r = fetch(half(m)) for m in ns as shape string"),
            "unproved",
        ),
        (
            format!("resource r = fetch(m) for m in ns key=half(m) as shape string"),
            "unproved",
        ),
        (
            format!("resource r = fetch(m) for m in ns.map((x) => half(x)) as shape string"),
            "unproved",
        ),
        (
            "resource r = fetch(1) as shape string else fetch(half(11))".into(),
            "violated",
        ),
        (paged("half(11)", "page.next"), "violated"),
        (
            paged("1", "half(page.size) > 1 ? page.next : none"),
            "unproved",
        ),
    ] {
        for made in app(&format!("{count}  {resource}\n")) {
            let error = made.expect_err(&resource);
            assert_eq!(
                error.id,
                format!("type-refinement-{id}"),
                "{resource}: {error}"
            );
        }
    }
    // What `when` says holds for the request.
    for resource in [
        format!("resource r = fetch(half(5)) {shape}"),
        format!("resource r = fetch(half(n)) when n >= 0 && n <= 10 {shape}"),
        format!(
            "resource r = fetch(half(n)) when n >= 0 && n <= 10 {shape}\n  derive idle = r is Idle"
        ),
    ] {
        for made in app(&format!("{count}  {resource}\n")) {
            made.unwrap_or_else(|e| panic!("{resource}: {e}"));
        }
    }
}

/// `provide:` and `slot:` take an action by its name, so no expression around one hides its
/// `where`.
#[test]
fn a_choice_of_actions_is_not_provided() {
    let app = |bound: &str, section: &str, pick: &str| {
        let (show, inside) = match section {
            "provide" => ("Panel()", "Pick()"),
            _ => ("Panel():\n      Pick()", "children"),
        };
        contract::compile(&format!("store Desk:\n  state name = \"a\"\n  action edit(value: string{bound}):\n    name = \"b\"\n\ncomponent App:\n  store desk = Desk()\n  provide:\n    desk\n  view:\n    {show}\n\ncomponent Panel:\n  inject:\n    desk: Desk\n  state flag = false\n  derive named = desk.edit\n  action other(value: string):\n    flag = value != \"\"\n  {section}:\n    pick = {pick}\n  view:\n    {inside}\n\ncomponent Pick:\n  inject:\n    pick: action(string)\n  view:\n    button \"x\" press=pick(\"\")\n").replace(if pick == "named" { "" } else { "  derive named = desk.edit\n" }, ""))
    };
    for section in ["provide", "slot"] {
        let plain = app(" where !isEmpty", section, "desk.edit").expect_err(section);
        assert_eq!(plain.id, "type-refinement-unproved", "{section}: {plain}");
        app("", section, "desk.edit").unwrap_or_else(|e| panic!("{section}: {e}"));
        for pick in [
            "flag ? desk.edit : other",
            "flag ? other : desk.edit",
            "flag ? other : (flag ? desk.edit : other)",
        ] {
            for bound in ["", " where !isEmpty"] {
                let error = app(bound, section, pick).expect_err(pick);
                assert_eq!(error.id, "type-action-provide-shape", "{pick}: {error}");
            }
        }
        let error = app(" where !isEmpty", section, "named").expect_err("named");
        assert_eq!(error.id, "type-refinement-unproved", "{section}: {error}");
    }
}

/// The page of a child route stands below its parent's store, whatever it reads of it.
#[test]
fn a_child_route_takes_the_store_of_its_parent() {
    let app = |view: &str| {
        format!("source load(id: string) -> string:\n  url \"https://a.example/{{id}}\"\n\nroutes nav:\n  home \"/\" Home\n  order \"/orders\" OrderScreen:\n    notes \"/orders/notes\" Notes\n\nstore Desk(id: string):\n  state name = \"a\"\n  resource order = load(id) as shape string else empty()\n\ncomponent App:\n  view:\n    main:\n      outlet\n\ncomponent Home:\n  view:\n    text \"home\"\n\ncomponent OrderScreen:\n  store desk = Desk(\"7\")\n  provide:\n    desk\n  view:\n    text desk.name\n\ncomponent Notes:\n  inject:\n    desk: Desk\n  view:\n    {view}\n")
    };
    for view in [
        "text desk.name",
        "text \"x\"",
        "text (pending(desk.order) ? \"1\" : \"2\")",
        "Inner()\n\ncomponent Inner:\n  inject:\n    desk: Desk\n  view:\n    text \"x\"",
    ] {
        contract::compile(&app(view)).unwrap_or_else(|e| panic!("{view}: {e}"));
        let error =
            contract::compile(&app(view).replace("  provide:\n    desk\n", "")).unwrap_err();
        assert_eq!(error.id, "syntax-store-inject", "{view}: {error}");
    }
}

/// No default can stand for a store, whether or not a component above provides one.
#[test]
fn the_inject_of_a_store_has_no_default() {
    let app = |default: &str, provide: &str| {
        contract::compile(&format!("store Desk:\n  state name = \"a\"\n\ncomponent App:\n  store desk = Desk()\n{provide}  view:\n    Reader()\n\ncomponent Reader:\n  inject:\n    desk: Desk{default}\n  view:\n    text \"x\"\n"))
    };
    let provide = "  provide:\n    desk\n";
    app("", provide).unwrap();
    for default in [" = 42", " = \"a\""] {
        for provide in [provide, ""] {
            let error = app(default, provide).expect_err(default);
            assert_eq!(error.id, "syntax-store-inject", "{error}");
            assert!(error.message.contains("default"), "{error}");
        }
    }
}

/// An author can write `__gate_` at the start of a name, and no store has made that one.
#[test]
fn a_prop_named_as_a_gate_keeps_its_symbol() {
    let dir = Folder::new();
    let path = dir.join("app.contract");
    let source = "component App:\n  view:\n    Door(__gate_open=true)\n\ncomponent Door:\n  props:\n    __gate_open: bool\n  view:\n    text (__gate_open ? \"1\" : \"2\")\n";
    std::fs::write(&path, source).unwrap();
    let symbols = contract::symbols_json(&path, Some("__gate_open")).unwrap();
    let symbols: serde_json::Value = serde_json::from_str(&symbols).unwrap();
    assert_eq!(symbols["definitions"][0]["kind"], "prop", "{symbols}");
    let references = symbols["references"].as_array().unwrap();
    assert_eq!(references.len(), 2, "{symbols}");
}

/// One source text gives a store that nobody owns what a file gives it.
#[test]
fn a_source_text_reads_the_built_in_calls_of_a_store_without_an_owner() {
    for (members, id) in [
        ("  mutation outcome as shape string\n  action go:\n    send outcome = share(url=\"https://a.example\")\n", None),
        ("  resource placed = placedWidgets(\"word\") as shape string else empty()\n", Some("placed-widgets")),
    ] {
        let source = format!("component App:\n  view:\n    text \"x\"\n\nstore Desk:\n{members}");
        let dir = Folder::new();
        let path = dir.join("app.contract");
        std::fs::write(&path, &source).unwrap();
        let file = contract::compile_path(&path).err().map(|e| e.id);
        let text = contract::compile(&source).err();
        assert_eq!(text.as_ref().map(|e| &*e.id), id, "{members}: {text:?}");
        assert_eq!(file.as_deref(), id, "{members}");
    }
}

/// A mutation that refreshes what it is given does not reach into a store either.
#[test]
fn a_resource_of_a_store_is_not_refreshed_through_an_input() {
    let app = |owned: &str, given: &str, editor: &str| {
        contract::compile(&format!("source load() -> string:\n  url \"https://a.example/notes\"\nsource save() -> string:\n  method \"POST\"\n  url \"https://a.example/save\"\n\nstore Desk:\n  resource order = load() as shape string else empty()\n\ncomponent App:\n{owned}  provide:\n    entries = {given}\n  view:\n    Editor{}\n\n{editor}  mutation saved as shape string refreshes entries\n  action go:\n    send saved = save()\n  view:\n    button entries press=go\n",
            if editor.contains("inject") { "()".to_owned() } else { format!("(entries={given})") }))
    };
    let order = "  resource order = load() as shape string else empty()\n";
    for editor in [
        "component Editor:\n  inject:\n    entries: string\n",
        "component Editor(entries: string):\n",
    ] {
        app(order, "order", editor).unwrap_or_else(|e| panic!("{editor}: {e}"));
        let error = app("  store desk = Desk()\n", "desk.order", editor).expect_err(editor);
        assert_eq!(error.id, "syntax-store-access", "{editor}: {error}");
        assert!(
            error.message.contains("only the store's own actions"),
            "{error}"
        );
    }
}
