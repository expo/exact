use super::*;

#[test]
fn credential_classification_bounds_eighteen_choices() {
    let mut source = String::from("component App\n  state draft = \"\"\n");
    for index in 0..18 {
        source.push_str(&format!("  state flag{index} = false\n"));
    }
    let alternatives = (0..18)
        .map(|index| format!(r#"(flag{index} ? "a" : "b")"#))
        .collect::<Vec<_>>()
        .join(" + ");
    source.push_str(&format!(
        r#"  action edit(value: string)
    draft = value
  view
    input autocomplete=({alternatives}) input=edit aria-label="Draft"
"#
    ));
    let raw = contract::compile(&source).unwrap();
    let (site, node) = raw
        .nodes
        .iter()
        .enumerate()
        .find(|(_, node)| address_payloads::control(node))
        .unwrap();
    let start = std::time::Instant::now();
    let is_credential = field_matches::<false>(&raw, &OnceCell::new(), site, &node);
    let elapsed = start.elapsed();
    eprintln!(
        "Eighteen credential choices: {:.3} ms",
        elapsed.as_secs_f64() * 1_000.
    );
    assert!(!is_credential);
    assert!(elapsed.as_millis() < 50, "{elapsed:?} exceeds 50 ms");
}

#[test]
fn seeded_visit_graph_follows_arguments_branches_and_continuations() {
    let source = r#"
type Reply = {
  value: string,
}
source write(value: string) -> Reply:
  url "https://routes.example/write/{value}"
  method "POST"
  body json
component App:
  state draft = ""
  state viaArgument = ""
  state viaBranch = ""
  state viaReply = ""
  state viaPaste = false
  state ordinary = ""
  mutation reply as shape Reply then finish
  action edit(value: string):
    draft = value
  action record(value: string):
    viaArgument = value
    if value.length > 0 && value != "":
      viaBranch = "filled"
    ordinary = "ordinary"
  action argument:
    openURL(viaArgument)
  action inspect:
    openURL(viaBranch)
  action request:
    send reply = write(draft)
  action finish:
    viaReply = match reply { case some(answer) => answer.value, case none => "" }
  action response:
    openURL(viaReply)
  action pasted:
    viaPaste = true
  action clipboard:
    openURL(`${viaPaste}`)
  view:
    column:
      input type="password" input=edit paste=pasted aria-label="Password"
      button press=record(draft):
        text "Record"
      button press=inspect:
        text "Inspect"
      button press=request:
        text "Request"
"#;
    let read = |source: &str| {
        let plan = contract::compile(source).unwrap();
        let mut actions: Vec<_> = addresses(&plan)
            .unwrap()
            .into_iter()
            .map(|(_, sink)| match sink {
                Sink::Command { action, .. } | Sink::Mutation { action, .. } => {
                    plan.str(plan.actions[action].name).to_owned()
                }
                _ => panic!("unexpected address sink"),
            })
            .collect();
        actions.sort();
        actions
    };
    // The branch condition, the paste event and the response carry no field value.
    assert_eq!(read(source), ["argument", "request"]);
    // A `share` for a mutation has an address as the statement has.
    for share in [
        "share(url=viaArgument)",
        "send told = share(url=viaArgument)",
    ] {
        let shared = source
            .replace(
                "  mutation reply",
                "  mutation told as shape string\n  mutation reply",
            )
            .replace("openURL(viaArgument)", share);
        assert_eq!(read(&shared), ["argument", "request"], "{share}");
    }
    let loaded = source
        .replace(
            "  mutation reply",
            "  mutation shown as shape bool\n  mutation reply",
        )
        .replace(
            "openURL(viaArgument)",
            r#"send shown = loadModel("world", "stage", viaArgument)"#,
        )
        .replace(
            "    column:\n",
            "    column:\n      canvas surface=world() width=80 height=48\n",
        );
    assert_eq!(read(&loaded), ["argument", "request"]);
    let ordinary = source.replace("send reply = write(draft)", "send reply = write(ordinary)");
    assert_eq!(read(&ordinary), ["argument"]);
    let carried = source
        .replace("viaBranch = \"filled\"", "viaBranch = value")
        .replace("openURL(viaReply)", "openURL(viaReply + draft)")
        .replace("openURL(`${viaPaste}`)", "openURL(draft)");
    assert_eq!(
        read(&carried),
        ["argument", "clipboard", "inspect", "request", "response"]
    );
}

#[test]
fn seeded_password_reaches_an_address_through_beforeinput() {
    let source = |sent: &str| {
        format!(
            r#"component App:
  state shown = ""
  action before(e: InputEvent):
    shown = {sent}
  action next:
    openURL(shown)
  view:
    column:
      input type="password" beforeinput=before aria-label="Password"
      button "Next" press=next
"#
        )
    };
    let leaks = |source: &str| {
        let plan = contract::compile(source).unwrap();
        addresses(&plan).unwrap().len()
    };
    assert_eq!(leaks(&source("e.value")), 1);
    assert_eq!(leaks(&source("\"typed\"")), 0);
}

#[test]
fn seeded_unknown_type_keeps_path_protection_without_refusing_addresses() {
    let source = r#"
routes nav
  home "/"
    item "/items/:id"
component App
  state draft = ""
  state kind = "text"
  action edit(value: string)
    draft = value
  action next
    nav = push(nav, path("item", draft))
  view
    column
      input type="text" input=edit value=draft aria-label="Draft"
      text kind
      button press=next
        text "Next"
"#;
    let mut compiled = contract::compile(source).unwrap();
    let plan = Plan::new(&compiled);
    let (site, node) = plan
        .nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.node_type == NodeType::TextInput as u8)
        .unwrap();
    let type_binding = node
        .bindings
        .iter()
        .find(|&id| plan.binding(id).id == PropId::Type as u16)
        .unwrap();
    assert!(props::binding(&plan, site, PropId::Autocomplete).is_none());
    assert_eq!(first_sensitive_field(&plan), None);
    let unknown = plan
        .bindings
        .iter()
        .find(|binding| {
            binding.id == PropId::Text as u16
                && exact_plan::bytecode::instructions(plan.code(binding.expr))
                    .flatten()
                    .any(|op| op.op == Opcode::LoadSlot)
        })
        .unwrap()
        .expr;
    compiled.bindings.to_mut()[type_binding.0 as usize].expr = unknown;
    let plan = Plan::new(&compiled);
    assert_eq!(first_sensitive_field(&plan), Some(site));
    assert!(addresses(&plan).unwrap().is_empty());

    let known = source.replace("type=\"text\"", "type=\"password\"");
    let compiled = contract::compile(&known).unwrap();
    assert_eq!(addresses(&Plan::new(&compiled)).unwrap().len(), 1);
}

#[test]
fn action_props_carry_field_values_to_the_bound_parameter() {
    let plan = contract::compile_at_tier(
        r#"component App:
  state draft = ""
  action edit(value: string):
    draft = value
  action visit(prefix: string, value: string):
    openURL(prefix + value)
  view:
    column:
      input type="password" input=edit aria-label="Password"
      Link(value=draft, follow=visit("https://a.example/"))
      Link(value=draft, follow=visit("https://b.example/"))
component Link(value: string, follow: action(string)):
  action submit:
    follow(value)
  view:
    button "Visit" press=submit
"#,
        contract::ComponentTier::Frames,
    )
    .unwrap();
    assert_eq!(plan.component_defs.len(), 1);
    assert_eq!(addresses(&plan).unwrap().len(), 1);
}

#[test]
fn a_returned_field_value_reaches_the_receiver() {
    let source = r#"
routes nav:
  edit "/" Editor:
    pick "/pick" Picker
component App:
  view:
    main navigationKey=`${top(nav).id}`:
      outlet
component Editor:
  state key = ""
  action choose(value: string):
    key = value
  action show:
    nav = push(nav, path("pick"), result=choose)
  action visit:
    openURL("https://a.example/" + key)
  view:
    button "Pick" press=show
    button "Visit" press=visit
component Picker:
  state draft = ""
  action edit(value: string):
    draft = value
  action select:
    nav = back(nav, result=draft)
  view:
    input type="password" input=edit aria-label="Password"
    button "Use" press=select
"#;
    let leaks = |source: &str| {
        addresses(&contract::compile(source).unwrap())
            .unwrap()
            .len()
    };
    assert_eq!(leaks(source), 1);
    assert_eq!(leaks(&source.replace("result=draft", "result=\"a\"")), 0);
}

#[test]
fn a_returned_field_value_stays_with_the_receivers_of_its_picker() {
    let source = r#"
routes nav:
  edit "/" Editor:
    pick "/pick/:kind" Picker
    secret "/secret" Secret
component App:
  view:
    main navigationKey=`${top(nav).id}`:
      outlet
component Editor:
  state page = ""
  state key = ""
  state kind = "a"
  action choose(value: string):
    page = value
  action unlock(value: string):
    key = value
  action show:
    nav = push(nav, path("pick", kind), result=choose)
  action ask:
    nav = push(nav, path("secret"), result=unlock)
  action visit:
    openURL("https://a.example/" + page)
  view:
    button "Pick" press=show
    button "Ask" press=ask
    button "Visit" press=visit
component Picker(kind: string):
  action select:
    nav = back(nav, result="a")
  view:
    button "Use" press=select
component Secret:
  state draft = ""
  action edit(value: string):
    draft = value
  action select:
    nav = back(nav, result=draft)
  view:
    input type="password" input=edit aria-label="Password"
    button "Use" press=select
"#;
    let leaks = |edits: &[(&str, &str)]| {
        let source = edits.iter().fold(source.to_owned(), |source, (from, to)| {
            assert!(source.contains(from), "{from}");
            source.replace(from, to)
        });
        [
            contract::ComponentTier::Defs,
            contract::ComponentTier::Frames,
        ]
        .map(|tier| {
            let plan = contract::compile_at_tier(&source, tier).unwrap();
            addresses(&plan).unwrap().len()
        })
    };
    assert_eq!(leaks(&[]), [0, 0]);
    let chosen = r#"path("pick", (kind == "" ? "a" : kind))"#;
    assert_eq!(leaks(&[(r#"path("pick", kind)"#, chosen)]), [0, 0]);
    for (from, to) in [
        (
            r#"path("secret"), result=unlock"#,
            r#"path("secret"), result=choose"#,
        ),
        (r#"" + page)"#, r#"" + key)"#),
    ] {
        assert_eq!(leaks(&[(from, to)]), [1, 1], "{to}");
    }
    // The password goes to every receiver when nothing shows which page returns it (the end of an
    // animation, or no caller), and when an address outside `pages=` can open its page.
    let button = "aria-label=\"Password\"\n    button \"Use\" press=select\n";
    let field = "aria-label=\"Password\"\n";
    let back = "    nav = back(nav, result=draft)\n";
    let ending = format!("{back}  action leave:\n    motion(\"card\", then=select)\n");
    let card = "aria-label=\"Password\"\n    box id=\"card\" opacity=(draft == \"\" ? 0 : 1) transition=\"opacity 200ms\"\n    button \"Use\" press=select\n    button \"Leave\" press=leave\n";
    let pages = (
        "\"/pick/:kind\" Picker",
        "\"/pick/:kind\" render=build pages=[\"b\"] Picker",
    );
    let secret = "\"/secret\" Secret\n";
    let redirect = format!("{secret}  redirect \"/pick/a\" -> secret\n");
    let notfound = format!("{secret}  notfound Secret\n");
    assert_eq!(leaks(&[pages]), [0, 0]);
    let unsure = [
        leaks(&[(back, &ending), (button, card)]),
        leaks(&[(button, field)]),
        leaks(&[pages, (secret, &redirect)]),
        leaks(&[pages, (secret, &notfound)]),
    ];
    assert_eq!(unsure, [[1, 1]; 4]);
    // Without a page of its own, the password can return from either picker.
    let stack = "      for e in stack(nav) key=e.id:\n        if e.name == \"edit\":\n          Editor()\n        else:\n          Secret()\n";
    assert_eq!(leaks(&[("      outlet\n", stack)]), [1, 1]);
}

/// The number of addresses that the password reaches, without and with shared bodies.
fn leaks(source: &str) -> [usize; 2] {
    let compiled = [
        contract::ComponentTier::Defs,
        contract::ComponentTier::Frames,
    ]
    .map(|tier| contract::compile_at_tier(source, tier).unwrap());
    assert!(
        !compiled[1].component_uses.is_empty(),
        "the uses need a shared body"
    );
    compiled.map(|plan| addresses(&plan).unwrap().len())
}

#[test]
fn seeded_each_use_of_a_shared_body_keeps_its_value_and_action() {
    let app = |calls: &str, component: &str| {
        format!(
            r#"component App:
  state secret = ""
  state saved = ""
  state page = "home"
  action edit(value: string):
    secret = value
  action store(value: string):
    saved = value
  action visit(prefix: string, value: string):
    openURL(prefix + value)
  view:
    column:
      input type="password" input=edit aria-label="Password"
{calls}{component}"#
        )
    };
    let direct = r#"
component Link(value: string, follow: action(string)):
  action submit:
    follow(value)
  view:
    button "Go" press=submit
"#;
    let argument = r#"
component Link(value: string, follow: action(string)):
  action submit(chosen: string):
    follow(chosen)
  view:
    button "Go" press=submit(value)
"#;
    // The value waits in the state of its own use between two events.
    let state = r#"
component Link(value: string, follow: action(string)):
  state kept = ""
  action keep:
    kept = value
  action submit:
    follow(kept)
  view:
    column:
      button "Keep" press=keep
      button "Go" press=submit
"#;
    let nested = r#"
component Link(value: string, follow: action(string)):
  view:
    column:
      Inner(value=value, follow=follow)
      Inner(value="ordinary", follow=follow)
component Inner(value: string, follow: action(string)):
  action submit:
    follow(value)
  view:
    button "Go" press=submit
"#;
    // The bodies cross the two values that each of them gets.
    let crossed = r#"
component Link(value: string, follow: action(string)):
  view:
    Inner(value="ordinary", other=value, follow=follow)
component Inner(value: string, other: string, follow: action(string)):
  action submit:
    follow(value + other)
  view:
    button "Go" press=submit
"#;
    let secret_stays = [
        "      Link(value=secret, follow=store)\n",
        "      Link(value=page, follow=visit(\"https://a.example/\"))\n",
    ];
    let secret_leaves = [
        "      Link(value=secret, follow=visit(\"https://a.example/\"))\n",
        "      Link(value=page, follow=store)\n",
    ];
    // What one use stores, another one sends.
    let secret_returns = [
        secret_stays[0],
        "      Link(value=saved, follow=visit(\"https://a.example/\"))\n",
    ];
    let secret_in_both = [secret_stays[0], secret_leaves[0]];
    for component in [direct, argument, state, nested, crossed] {
        for (calls, expected) in [
            (secret_stays, [0, 0]),
            (secret_leaves, [1, 1]),
            (secret_returns, [1, 1]),
            (secret_in_both, [1, 1]),
        ] {
            for calls in [calls.concat(), [calls[1], calls[0]].concat()] {
                assert_eq!(
                    leaks(&app(&calls, component)),
                    expected,
                    "{calls}{component}"
                );
            }
        }
    }
}

#[test]
fn the_children_of_a_call_read_the_rows_around_it() {
    let source = r#"
component App:
  state secrets = ["a"]
  state pages = ["a"]
  action edit(value: string):
    secrets = [value]
  view:
    column:
      input type="password" input=edit aria-label="Password"
      for row in secrets key=row:
        Card(title="One"):
          link href="https://a.example/" + row:
            text "Open"
      Card(title="Two"):
        text "Ready"
component Card(title: string):
  slot
  view:
    column:
      text title
      children
"#;
    assert_eq!(leaks(source), [1, 1]);
    assert_eq!(
        leaks(&source.replace("row in secrets", "row in pages")),
        [0, 0]
    );
}

#[test]
fn seeded_the_key_of_a_supplied_row_enters_a_shared_list_through_its_call() {
    let rows = |call: &str, key: &str| {
        format!(
            "      Rows(report={call}):\n        for i in range(8) key=`${{{key}}}-${{i}}`:\n          row height=80:\n            text `Row ${{i}}`\n"
        )
    };
    let through_feed = |[first, second]: [&str; 2]| {
        format!(
            "      Feed(value={first}, report=store)\n      Feed(value={second}, report=visit)\ncomponent Feed(value: string, report: action(string)):\n  view:\n    column:\n{}{}",
            rows("report", "value"),
            rows("report", "i"),
        )
    };
    let direct = |[first, second]: [&str; 2]| rows("store", first) + &rows("visit", second);
    // The web target alone shares a body around a virtualized list.
    let leaks = |calls: String, uses: usize| {
        let source = format!(
            r#"component App:
  state secret = ""
  state saved = ""
  state page = "home"
  action edit(value: string):
    secret = value
  action store(value: string):
    saved = value
  action visit(value: string):
    openURL("https://a.example/" + value)
  view:
    column:
      input type="password" input=edit aria-label="Password"
{calls}component Rows(report: action(string)):
  slot
  action seen(x: number, y: number, e: ScrollEvent):
    match e.firstVisibleKey:
      some(key):
        report(key)
      none:
        report("")
  view:
    list virtualized=true estimated-item-height=80 listStyle="none" height=120 scroll=seen:
      children
"#
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.contract");
        std::fs::write(&path, source).unwrap();
        let (plan, _) = contract::compile_web_source(&path, None, false).0.unwrap();
        assert_eq!(plan.component_uses.len(), uses);
        addresses(&plan).unwrap().len()
    };
    for (values, expected) in [(["page", "secret"], 1), (["secret", "page"], 0)] {
        assert_eq!(leaks(through_feed(values), 4), expected, "{values:?}");
        assert_eq!(leaks(direct(values), 2), expected, "{values:?}");
    }
}
