//! What holds for a store as it does for its members by hand (LLP 1035.005.004).

use crate::exact_runner::{DataError, DataSource, Event, Kernel, Runner};
use crate::folder::Folder;
use exact_plan::collection::{Admission, CollectionPlan};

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

struct Empty;

impl DataSource for Empty {
    fn query(
        &mut self,
        source: &str,
        _: &[exact_plan::Value],
    ) -> Result<exact_plan::Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
}

/// A name of the owner or of the root takes no call that a store makes to a standard function,
/// with the store in the same file and in a file of its own.
#[test]
fn a_store_calls_the_standard_function_that_its_owner_hides() {
    const STORE: &str = "store Desk(start: number = floor(1.5)):\n  state count = floor(start)\n  derive down = floor(start)\n  resource note = load(floor(start)) as shape string else empty()\n  action edit(to: number):\n    requires floor(to) > 0\n    let whole = floor(to)\n    count = whole + floor(0.5)\n";
    const SOURCE: &str = "source load(n: number) -> string:\n  url \"https://a.example/{n}\"\n\n";
    const SHOWN: &str = "column:\n      text `${desk.count} ${desk.down}` testId=\"line\"\n      button \"More\" testId=\"more\" press=more";
    let files = |taken: &str, screen: bool, apart: bool| {
        let owner = format!("{taken}  store desk = Desk()\n  action more:\n    desk.edit(2.5)\n");
        let app = match screen {
            false => format!("component App:\n{owner}  view:\n    {SHOWN}\n"),
            true => format!("routes nav:\n  home \"/\" Home\n\ncomponent App:\n{taken}  view:\n    main:\n      outlet\n\ncomponent Home:\n{owner}  view:\n    {SHOWN}\n"),
        };
        let app = format!("{SOURCE}{app}");
        let store = STORE.to_owned();
        match apart {
            true => vec![
                (
                    "app.contract",
                    format!("use Desk from \"./desk.contract\"\n{app}"),
                ),
                ("desk.contract", store),
            ],
            false => vec![("app.contract", format!("{app}\n{store}"))],
        }
    };
    let line = |files: &[(&str, String)]| {
        let files: Vec<_> = files
            .iter()
            .map(|(name, text)| (*name, &text[..]))
            .collect();
        let plan = contract::compile_path(&Folder::app(&files)).map_err(|e| format!("{e:?}"))?;
        let mut r = Runner::boot(
            plan,
            Empty,
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .map_err(|e| format!("{e:?}"))?;
        let shown = |r: &Runner<Empty>| {
            let k = r.kernel();
            let node = k.node_by_key(k.find_by_test_id("line")[0]).unwrap();
            node.props
                .str(exact_kernel_style::PropId::Text)
                .unwrap()
                .to_string()
        };
        let first = shown(&r);
        let button = r.kernel().find_by_test_id("more")[0];
        let button = r.kernel().node_by_key(button).unwrap().id;
        r.dispatch(button, Event::Press)
            .map_err(|e| format!("{e:?}"))?;
        Ok::<_, String>([first, shown(&r)])
    };
    let mut wrong = Vec::new();
    for taken in [
        "",
        "  state n = 0\n  action floor:\n    n = n + 1\n",
        "  state floor = 7\n",
        "  derive floor = 7\n",
    ] {
        for (screen, apart) in [(false, false), (false, true), (true, false), (true, true)] {
            let got = line(&files(taken, screen, apart));
            if got != Ok(["1 1".to_owned(), "2 1".to_owned()]) {
                wrong.push(format!("{taken:?} screen={screen} apart={apart}: {got:?}"));
            }
        }
    }
    // A function of another file is no function of the store's.
    for screen in [false, true] {
        let mut files = files("", screen, true);
        files[0].1 += "\nfn floor(n: number) -> number = n + 40\n";
        let got = line(&files);
        if got != Ok(["1 1".to_owned(), "2 1".to_owned()]) {
            wrong.push(format!("fn screen={screen}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `operation(saved)` in a store means what it does there, whatever its owner declares.
#[test]
fn a_store_reads_a_kept_request_beside_an_owner_with_that_name() {
    const SOURCE: &str = "source save(x: string) -> string:\n  method \"POST\"\n  url \"https://a.example/{operation}/{x}\"\n\n";
    let app = |owner: &str, store: &str| {
        let source = format!("{SOURCE}component App:\n{owner}  store desk = Desk()\n  view:\n    text (desk.queued ? \"kept\" : \"not kept\")\n\nstore Desk():\n{store}  mutation saved as shape string keep 5m\n  derive queued = operation(saved).isSome()\n  action go:\n    send saved = save(\"a\")\n");
        contract::compile(&source).map(|plan| format!("{plan:?}").replace("marked", "operation"))
    };
    let alone = app("  state marked = \"\"\n", "").unwrap();
    assert_eq!(app("  state operation = \"\"\n", "").unwrap(), alone);
    // The store's own declaration hides it there, as in a component.
    let hidden = app("", "  state operation = \"\"\n").unwrap_err();
    assert!(hidden.message.contains("operation"), "{hidden}");
}

/// A store can have any name that a component can, also in the files that import it.
#[test]
fn a_store_with_a_name_in_lower_case_is_called_by_its_readers() {
    let store =
        "store orderDesk():\n  state draft = \"\"\n  action save(to: string):\n    draft = to\n";
    let app = "component App:\n  store desk = orderDesk()\n  provide:\n    desk\n  view:\n    Editor()\n\ncomponent Editor:\n  inject:\n    desk: orderDesk\n  action write:\n    desk.save(\"a\")\n  view:\n    button desk.draft press=write\n";
    let plan = contract::compile(&format!("{app}\n{store}")).unwrap();
    assert!(format!("{plan:?}").contains("desk.draft"));
    let used = format!("use orderDesk from \"./desk.contract\"\n\n{app}");
    contract::compile_path(&Folder::app(&[
        ("app.contract", &used),
        ("desk.contract", store),
    ]))
    .unwrap();
}

/// The compiler names the `when` of `desk.order` with a prefix, which no store takes for its own.
#[test]
fn a_store_does_not_take_the_prefix_of_the_compilers_names() {
    let store = "store Desk():\n  state draft = \"\"\n";
    let owner = "component App:\n  store __gate_desk = Desk()\n  view:\n    text \"x\"\n";
    let reader = "component App:\n  store desk = Desk()\n  provide:\n    __gate_desk = desk\n  view:\n    Reader()\n\ncomponent Reader:\n  inject:\n    __gate_desk: Desk\n  view:\n    text __gate_desk.draft\n";
    for app in [owner, reader] {
        let refused = contract::compile(&format!("{app}\n{store}")).unwrap_err();
        assert_eq!(refused.id, "syntax-store-name", "{refused}");
    }
}

/// What a store can do with a write, and what its owner can read of it.
#[test]
fn each_store_line_has_its_own_status_of_a_write() {
    let app = |members: &str, shown: &str| {
        let source = format!("type Note = {{ id: string, title: string }}\n\ncollection notes: Note key id origin:\n  order (id)\n\ncomponent App:\n  store one = Desk()\n  store two = Desk()\n  view:\n    column:\n      {shown}\n      Side()\n      list virtualized=true height=384 estimated-item-height=48:\n        for n in notes:\n          text n.title\n\ncomponent Side:\n  store one = Desk()\n  view:\n    button \"s\" press=one.add disabled=pending(one.added)\n\nstore Desk():\n  state last = \"\"\n{members}");
        let root = Folder::app(&[("app.contract", &source)]);
        let built = contract::CompileSession::new().compile_path_ported(&root);
        built.map(|built| {
            let contract::PortCompiled::Collection(app) = built else {
                panic!("the app has a collection")
            };
            let plan = CollectionPlan::decode(&app.envelope, Admission::Open).unwrap();
            let sites = plan
                .declaration()
                .sites
                .iter()
                .map(|s| s.pending.unwrap().0);
            let mut slots: Vec<_> = sites.collect();
            slots.sort();
            slots
        })
    };
    let add =
        "  action add:\n    write added = notes.add(Note(title=\"a\"))\n    last = added.id\n";
    let slots = app(
        add,
        "button \"x\" press=one.add disabled=pending(two.added)",
    )
    .unwrap();
    assert_eq!(slots.len(), 3);
    assert!(slots.windows(2).all(|pair| pair[0] < pair[1]), "{slots:?}");

    // Each of the three owners has the write of its store and those of the two stores in it.
    let within = "  store a = Inner()\n  store b = Inner()\n  action add:\n    write added = notes.add(Note(title=\"a\"))\n    a.add()\n    b.add()\n\nstore Inner():\n  action add:\n    write added = notes.add(Note(title=\"b\"))\n";
    let mut slots = app(within, "button \"x\" press=two.add").unwrap();
    slots.dedup();
    assert_eq!(slots.len(), 9, "{slots:?}");

    for (members, shown, id, said) in [
        (
            add,
            "text one.added.id",
            "type-write-result-value",
            "in the same action block",
        ),
        (
            add,
            "text one.added",
            "type-write-result-value",
            "`pending(one.added)`",
        ),
        (
            add,
            "text (current(one.added) ? \"a\" : \"b\")",
            "type-current-argument",
            "`one.added` names a write",
        ),
        (
            "  action add:\n    write added = notes.add(Note(title=\"a\"))\n  action again:\n    write last = notes.add(Note(title=\"a\"))\n",
            "text \"x\"",
            "type-write-result-name",
            "`last` is already visible here",
        ),
        (
            "  action add:\n    write added = notes.add(Note(title=\"a\"))\n  action again:\n    write find = notes.add(Note(title=\"a\"))\n",
            "text \"x\"",
            "syntax-store-member",
            "rename `find`",
        ),
    ] {
        let refused = app(members, shown).unwrap_err();
        assert_eq!(refused[0].id, id, "{refused:?}");
        assert!(refused[0].message.contains(said), "{refused:?}");
    }
}

/// A store reads the status of its own write wherever it is declared, and a write in the store
/// around it can have the same name.
#[test]
fn a_store_owns_its_write_before_and_after_the_store_around_it() {
    let inner = "store Inner():\n  state last = \"\"\n  derive busy = pending(added) || failed(added)\n  action add:\n    write added = notes.add(Note(title=\"b\"))\n    last = added.id\n\n";
    let outer = |alias: &str, read: &str| {
        format!("store Outer():\n  store {alias} = Inner()\n  derive busy = {read}\n  action add:\n    write added = notes.add(Note(title=\"a\"))\n\n")
    };
    let app = |stores: &str| {
        let source = format!("type Note = {{ id: string, title: string }}\n\ncollection notes: Note key id origin:\n  order (id)\n\n{stores}component App:\n  store desk = Outer()\n  view:\n    column:\n      button \"x\" press=desk.add disabled=desk.busy\n      list virtualized=true height=384 estimated-item-height=48:\n        for n in notes:\n          text n.title\n");
        let root = Folder::app(&[("app.contract", &source)]);
        let built = contract::CompileSession::new().compile_path_ported(&root);
        built.map(|_| ())
    };
    let around = outer("inner", "pending(added)");
    for stores in [format!("{around}{inner}"), format!("{inner}{around}")] {
        app(&stores).unwrap_or_else(|e| panic!("{stores}{e:?}"));
    }
    // The name of a `store` line is taken, as that of any other member is.
    for read in ["pending(added)", "added.busy"] {
        let refused = app(&format!("{}{inner}", outer("added", read))).unwrap_err();
        assert_eq!(refused[0].id, "syntax-store-name", "{refused:?}");
    }
}

/// A guard, an `assert` and a property outside the component read no write by hand either. A guard
/// reads a derive of it, and a property in the component reads it.
#[test]
fn outside_its_owner_the_status_of_a_write_is_refused_as_by_hand() {
    let add = "  action add:\n    write added = notes.add(Note(title=\"a\"))\n  derive busy = pending(added)\n";
    let inside = "  always \"still\":\n    expect pending(§added) == false || §busy\n";
    let compile = |by_hand: bool, routes: &str, outside: &str| {
        let (prefix, members, store) = match by_hand {
            true => ("", add, String::new()),
            false => (
                "desk.",
                "  store desk = Desk()\n",
                format!("store Desk():\n{add}"),
            ),
        };
        let source = format!("type Note = {{ id: string, title: string }}\n\ncollection notes: Note key id origin:\n  order (id)\n\nroutes nav:\n  home \"/\" Home\n{routes}\ncomponent App:\n{members}{inside}  view:\n    main:\n      button \"a\" press=§add\n      outlet\n\ncomponent Home:\n  view:\n    list virtualized=true height=384 estimated-item-height=48:\n      for n in notes:\n        text n.title\n\n{outside}{store}");
        let root = Folder::app(&[("app.contract", &source.replace('§', prefix))]);
        let refused = contract::CompileSession::new().compile_path_ported(&root);
        refused
            .map(|_| ())
            .map_err(|e| (e[0].id.to_string(), e[0].message.replace("desk.", "")))
    };
    let guard = |when: &str| format!("  far \"/far\" Home\n    when {when} else redirect home\n");
    for (routes, outside, id) in [
        (
            guard("!pending(§added)"),
            "",
            Some("type-route-guard-scope"),
        ),
        (guard("!failed(§added)"), "", Some("type-route-guard-scope")),
        (
            String::new(),
            "assert App():\n  expect pending(§added) == false\n\n",
            Some("type-pending-argument"),
        ),
        (
            String::new(),
            "always \"still\":\n  expect pending(§added) == false\n\n",
            Some("syntax-property-component"),
        ),
        (guard("!§busy"), "", None),
    ] {
        let [store, hand] = [false, true].map(|by_hand| compile(by_hand, &routes, outside));
        assert_eq!(
            store.as_ref().err(),
            hand.as_ref().err(),
            "{routes}{outside}"
        );
        assert_eq!(
            store.err().map(|(id, _)| id).as_deref(),
            id,
            "{routes}{outside}"
        );
    }
}
