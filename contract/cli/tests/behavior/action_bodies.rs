use super::exact_runner::{Event, Kernel, Runner};
use crate::folder::Folder;
use exact_plan::{bytecode::instructions, Opcode, Plan, Value};
use std::path::Path;

fn boot(plan: Plan) -> Runner {
    Runner::boot(plan, (), Kernel::with_monospace(), Default::default(), "/").unwrap()
}

fn press(runner: &mut Runner, button: &str) {
    let key = runner.kernel().find_by_test_id(button)[0];
    let view = runner.kernel().node_by_key(key).unwrap().id;
    runner.dispatch(view, Event::Press).unwrap();
}

#[test]
fn an_action_can_add_a_photo_to_a_picked_file_list() {
    let source = r#"component App:
  state taken: Picked[] = []
  action addTaken(p: Picked):
    taken = taken.concat([p with { name: "cover.jpg" }])
  action addOne(path: string):
    addTaken(Picked(name="a.jpg", path=path, type="image/jpeg", size=10, width=none, height=none, duration=none))
  view:
    button "Add" press=addOne("app:/tmp/a.jpg") testId="add"
"#;
    let mut runner = boot(contract::compile(source).unwrap());
    press(&mut runner, "add");
    let file = Value::record(vec![
        Value::str("app:/tmp/a.jpg"),
        Value::str("cover.jpg"),
        Value::str("image/jpeg"),
        Value::Number(10.),
        Value::Option(None),
        Value::Option(None),
        Value::Option(None),
    ]);
    assert_eq!(runner.slot("taken"), Some(&Value::list(vec![file])));

    let measurements = "width=none, height=none, duration=none";
    let short = source.replace(&format!(", {measurements}"), "");
    let error = contract::compile(&short).unwrap_err();
    assert_eq!(error.id, "type-record-missing", "{error}");
    assert!(error.message.contains(measurements), "{error}");
    let error = contract::compile(&short.replace(", size=10", "")).unwrap_err();
    assert!(error.message.contains("`size`"), "{error}");
    assert!(!error.message.contains("size=none"), "{error}");
}

#[test]
fn picked_actions_still_bind_positional_arguments_beside_named_fields() {
    let source = r#"component App:
  state label = ""
  action Picked(prefix: string, file: Picked):
    label = prefix + file.name
  provide:
    save = Picked("Saved ")
  view:
    Form()
component Form:
  inject:
    save: action(Picked)
  view:
    Photo(Picked=save, path="app:/photo.jpg")
component Photo(Picked: action(Picked), path: string):
  view:
    button "Save" testId="save" press=Picked(Picked(path=path, name="b.jpg", type="image/jpeg", size=4, width=some(2), height=some(1), duration=none))
"#;
    let mut runner = boot(contract::compile(source).unwrap());
    press(&mut runner, "save");
    assert_eq!(runner.slot("label"), Some(&Value::str("Saved b.jpg")));
    let lean = contract::lean::lean_components(source, "photo").unwrap();
    assert!(lean.contains(r#"("save", (.call "Picked" ["#), "{lean}");
    assert!(lean.contains(r#"(.record "Picked" .none"#), "{lean}");
}

#[test]
fn a_picked_file_has_a_folder_path_only_in_an_app_that_uses_one() {
    let source = r#"component App:
  state taken: Picked[] = []
  state path = "none"
  action add:
    taken = [Picked(path="app:/tmp/a.jpg", name="a.jpg", type="image/jpeg", size=10, width=none, height=none, duration=none)]
  view:
    column:
      button "Add" press=add testId="add"
      text path
"#;
    let plain = contract::compile(source).unwrap();
    assert!(!exact_core_plan::relative_paths(&plain));
    for folder in [true, false] {
        let input = format!("input type=\"file\" webkitdirectory={folder} aria-label=\"Folder\"");
        let plan = contract::compile(&format!("{source}      {input}\n")).unwrap();
        assert_eq!(exact_core_plan::relative_paths(&plan), folder);
    }

    let read = source.replace("    taken = [", "    let one = ").replace(
        "duration=none)]",
        "duration=none)\n    path = `(${one.relativePath})`",
    );
    for (source, path) in [
        (read.clone(), "()"),
        (
            read.replace("duration=none)", "duration=none, relativePath=\"b/a.jpg\")"),
            "(b/a.jpg)",
        ),
    ] {
        let plan = contract::compile(&source).unwrap();
        assert!(exact_core_plan::relative_paths(&plan));
        let mut runner = boot(plan);
        press(&mut runner, "add");
        assert_eq!(runner.slot("path"), Some(&Value::str(path)));
    }
}

const NESTED: &str = r#"component App:
  state result = 0
  action accept(n: number):
    result = n
  view:
    column:
      Parent(value=2, callback=accept)
      Parent(value=7, callback=accept)

component Parent:
  props:
    value: number
    callback: action
  state count = 0
  action forward(n: number):
    let next = n + count
    count = count + 1
    callback(next)
  view:
    Child(value=value, callback=forward)

component Child:
  props:
    value: number
    callback: action
  action tap:
    callback(value)
  view:
    button press=tap testId=`tap-${value}`:
      text "Tap"
"#;

#[test]
fn lean_distinguishes_action_props_from_value_captures() {
    let typed = NESTED.replace("callback: action", "callback: action(number)");
    for source in [NESTED, &typed] {
        let emitted = contract::lean::lean_components(source, "nested").unwrap();
        assert_eq!(emitted.matches("action := true").count(), 2);
        assert_eq!(emitted.matches("action := false").count(), 2);
    }
}

#[test]
fn only_dispatchable_lifted_actions_need_their_own_bodies() {
    let path = Folder::app(&[("app.contract", &NESTED)]);
    let compiled = contract::compile_path_mapped_inline(&path, false);
    let (plan, map) = compiled.unwrap();
    let plan = Plan::decode(&plan.encode()).unwrap();
    assert_eq!(plan.actions.len(), 3);
    let mut ranges = std::collections::HashSet::new();
    plan.each_code(&mut |code| {
        ranges.insert(code);
    });
    assert_eq!(
        ranges.iter().map(|c| c.len as usize).sum::<usize>(),
        plan.code.len()
    );
    assert_eq!(plan.str(plan.actions[0].name), "accept");
    for handler in &plan.handlers {
        let action = plan.action(handler.action);
        assert!(plan.str(action.name).starts_with("tap#"));
        let mut lines = Vec::new();
        for op in instructions(plan.code(action.body)).map(Result::unwrap) {
            if op.op == Opcode::StoreSlot {
                let pc = (u64::from(handler.action.0) << 32) | op.pc as u64;
                let (_, (start, _)) = map.write(pc).unwrap();
                lines.push(start.line);
            }
        }
        assert_eq!(lines, [17, 4]);
    }
    let mut runner = boot(plan);
    for (button, expected) in [("tap-2", 2.), ("tap-7", 7.), ("tap-2", 3.)] {
        press(&mut runner, button);
        assert_eq!(runner.slot("result"), Some(&Value::Number(expected)));
    }
}

#[test]
fn equal_writes_stay_shared_after_unused_actions_are_dropped() {
    let reset = "  action reset:\n    result = 0\n  view:\n    column:\n";
    let source = NESTED.replacen("  view:\n    column:\n", reset, 1);
    let plan = contract::compile_inline(&source).unwrap();
    let names: Vec<_> = plan.actions.iter().map(|a| plan.str(a.name)).collect();
    assert!(!names.iter().any(|name| name.starts_with("forward")));
    assert_eq!(names[..2], ["accept", "reset"]);
    let [accept, reset] = [0, 1].map(|i| plan.actions[i].writes);
    assert_eq!(accept, reset);
    let slots: Vec<_> = accept.iter().map(|id| plan.write(id).slot).collect();
    assert_eq!(slots.len(), 1);
    assert_eq!(plan.str(plan.slots[slots[0].0 as usize].name), "result");
}

#[test]
fn forwarded_parameters_do_not_need_a_second_local() {
    let source = NESTED
        .replace(
            "component App:",
            "fn twice(x: number) -> number = x * 2\ncomponent App:",
        )
        .replace("callback(value)", "callback(twice(value))");
    let plan = contract::compile_at_tier(&source, contract::ComponentTier::Inline).unwrap();
    let action = plan.action(plan.handlers[0].action);
    let ops: Vec<_> = instructions(plan.code(action.body))
        .map(|op| op.unwrap().op)
        .collect();
    // The function result and the computed sum each need one binding.
    assert_eq!(
        ops.iter().filter(|&&op| op == Opcode::BindLocal).count(),
        2,
        "{ops:?}"
    );
}

#[test]
fn framed_handlers_and_local_calls_retain_their_lifted_targets() {
    let source = r#"component App:
  view:
    column:
      Panel(label="left")
      Panel(label="right")

component Panel:
  props:
    label: string
  state count = 0
  action unused:
    count = 100
  action bump:
    count = count + 1
  view:
    column role="group":
      Control(label=label, go=bump)
      text `${count}`

component Control:
  props:
    label: string
    go: action()
  action forward:
    go()
  view:
    column:
      button press=go testId=label:
        text label
      button "Forward" press=forward
"#;
    let plan = Plan::decode(&contract::compile(source).unwrap().encode()).unwrap();
    assert_eq!(plan.actions.len(), 4);
    assert_eq!(plan.component_use_actions.len(), 2);
    let prop = plan.handlers[0].action;
    assert!(plan.component_action_prop(prop).is_some());
    let forward = plan.action(plan.handlers[1].action);
    let call = instructions(plan.code(forward.body))
        .map(Result::unwrap)
        .find(|op| op.op == Opcode::CallActionProp)
        .unwrap();
    assert_eq!(call.args[0], u64::from(prop.0));
    for (index, arg) in plan.component_use_actions.iter().enumerate() {
        assert_eq!(
            plan.str(plan.action(arg.target).name),
            format!("bump#{}", index + 1)
        );
    }
}

#[test]
fn mutation_completions_and_send_locations_survive_compaction() {
    let source = r#"component App:
  view:
    column:
      Form(amount=2)
      Form(amount=3)
component Form:
  props:
    amount: number
  mutation saved as shape string then finish
  state count = 0
  action finish:
    count = count + amount
  action submit:
    send saved = save(amount)
  view:
    button press=submit:
      text `${count}`
"#;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/form.contract");
    let (plan, map) = contract::SourceMap::compile_path_source_capturing(
        &path,
        source,
        contract_lower::CaptureSites::Admission,
    )
    .unwrap();
    let map = map.unwrap();
    let plan = Plan::decode(&plan.encode()).unwrap();
    assert_eq!(plan.actions.len(), 4);
    for (i, mutation) in plan.mutations.iter().enumerate() {
        let then = plan.action(mutation.then.unwrap());
        assert_eq!(plan.str(then.name), format!("@then:saved#{}", i + 1));
        let id = plan.handlers[i].action;
        let send = instructions(plan.code(plan.action(id).body))
            .map(Result::unwrap)
            .find(|op| op.op == Opcode::Send)
            .unwrap();
        assert_eq!(send.args[0] as usize, i);
        assert_eq!(map.command(id, send.pc).unwrap().1.line, 14);
    }
}

#[test]
fn lifted_actions_capture_only_the_inputs_their_calls_read() {
    let source = r#"component App:
  state result = ""
  action record(tag: string, value: number):
    result = `${tag}=${value}`
  provide:
    scale = 3
    unused = 99
  view:
    column:
      Panel(step=2, base=5, save=record("save"), reset=record("reset"))
      text result

component Panel:
  props:
    step: number
    base: number
    save: action
    reset: action
  inject:
    scale: number
    unused: number
  state count = 0
  derive scaled = base * scale
  derive total = scaled + 1
  action bump:
    count = count + step
  action submit:
    if total > 0:
      commit(total)
  action commit(base: number):
    bump()
    save(base)
  action clear:
    reset(0)
  view:
    column:
      button press=bump testId="bump":
        text `${count}` testId="count"
      Leaf(run=submit)
      button "Clear" press=clear testId="clear"
      button "Submit" press=submit
      button "Commit" press=commit(0)

component Leaf:
  props:
    run: action
  action go:
    run()
  view:
    button "Go" press=go testId="go"
"#;
    let plan = Plan::decode(&contract::compile(source).unwrap().encode()).unwrap();
    let params = |name: &str| {
        let action = plan
            .actions
            .iter()
            .find(|a| plan.str(a.name) == name)
            .unwrap();
        action
            .params
            .iter()
            .map(|id| plan.str(plan.param(id).name))
            .collect::<Vec<_>>()
    };
    assert_eq!(params("bump#1"), ["@capture:1:0"]);
    assert_eq!(
        params("submit#1"),
        [
            "@capture:1:0",
            "@capture:1:1",
            "@capture:1:2",
            "@capture:1:a2:0"
        ]
    );
    let commit = params("commit#1");
    assert_eq!(commit.len(), 3);
    assert_eq!(commit[..2], ["@capture:1:0", "@capture:1:a2:0"]);
    assert_eq!(params("clear#1"), ["@capture:1:a3:0"]);
    assert_eq!(params("go#2").len(), 4);
    assert_eq!(
        plan.handlers.iter().map(|h| h.args.len).collect::<Vec<_>>(),
        [1, 4, 1, 4, 3]
    );
    let mut runner = boot(plan);
    for (id, result) in [("bump", ""), ("go", "save=16"), ("clear", "reset=0")] {
        press(&mut runner, id);
        assert_eq!(runner.slot("result"), Some(&Value::str(result)));
    }
    assert_eq!(runner.slot("count#1"), Some(&Value::Number(4.0)));
}

const LIST_ACTION: &str = r#"component App:
  state cards = ["A", "B"]
  state count = 0
  mutation saved as shape string
  action archive(e: ListActionEvent):
    send saved = archiveCards(e.keys)
  view:
    list:
      for card in cards key=card:
        button "Archive" id="archive" press=archive
"#;

#[test]
fn saved_list_actions_need_an_apple_target() {
    let path = Path::new("app.plan");
    for source in [
        LIST_ACTION.to_owned(),
        LIST_ACTION.replace("send saved = archiveCards(e.keys)", "count = e.keys.length"),
    ] {
        let bytes = contract::compile(&source).unwrap().encode();
        let plan = Plan::decode(&bytes).unwrap();
        for host in ["ios", "macos", "android", "linux", "windows", "web"] {
            let result = contract::check_plan_target(&plan, host, None, path);
            if matches!(host, "ios" | "macos") {
                result.unwrap();
            } else {
                let errors = result.expect_err(host);
                assert!(
                    errors.iter().any(|e| e.message.contains("ListActionEvent")),
                    "{errors:?}"
                );
            }
        }
    }
}

#[test]
fn web_reports_both_unsupported_declarations() {
    let path = Path::new("app.contract");
    let mut session = contract::CompileSession::new();
    let source = LIST_ACTION.replace("  state count = 0", "").replace(
        "    list:",
        r#"    list:
      text "Note" -exact-accessibility-default-focus=true"#,
    );
    session.set_contract_overlay(path, source);
    let errors = session
        .check_target(path, Some("web"), &mut Default::default())
        .err()
        .unwrap();
    for name in ["ListActionEvent", "-exact-accessibility-default-focus"] {
        assert!(
            errors.iter().any(|e| e.message.contains(name)),
            "{errors:?}"
        );
    }
}

#[test]
fn repeated_list_buttons_keep_the_callers_row() {
    let source = LIST_ACTION
        .replace("    list:", "    list listStyle=\"none\":")
        .replace(
            r#"        button "Archive" id="archive" press=archive"#,
            r#"        row:
          Cell(onArchive=archive)
          Cell(onArchive=archive)
component Cell:
  props:
    onArchive: action(ListActionEvent)
  view:
    button "Archive" press=onArchive"#,
        );
    let local = source.replace("onArchive=archive", "").replace(
        "props:\n    onArchive: action(ListActionEvent)",
        "state count = 0\n  action onArchive(e: ListActionEvent):\n    count = e.keys.length",
    );
    for app in [source, local] {
        contract::compile_at_tier(&app, contract::ComponentTier::Frames).unwrap();
    }
}

#[test]
fn list_action_requires_a_direct_send() {
    let source = LIST_ACTION.replace(
        "send saved = archiveCards(e.keys)",
        "save(e.keys)\n  action save(keys: string[]):\n    send saved = archiveCards(keys)",
    );
    let error = contract::compile(&source).unwrap_err();
    assert!(error.message.contains("directly"), "{error}");
}

#[test]
fn list_action_requires_a_keyed_button_and_one_completion() {
    let path = std::path::Path::new("app.contract");
    let mut session = contract::CompileSession::new();
    let source = LIST_ACTION;
    session.set_contract_overlay(path, source);
    for host in ["ios", "macos", "web", "android", "windows", "linux"] {
        let result = session.check_target(path, Some(host), &mut Default::default());
        if matches!(host, "ios" | "macos") {
            result.unwrap();
        } else {
            let errors = result.err().expect("unsupported host");
            assert!(
                errors.iter().any(|e| e.message.contains("ListActionEvent")
                    && e.message.contains("press=archive(card.id)")),
                "{host} {errors:?}"
            );
        }
    }
    let send = "send saved = archiveCards(e.keys)";
    for body in [
        format!("if count == 0:\n      {send}"),
        format!("{send}\n    count = 1"),
    ] {
        let error = contract::compile(&source.replace(send, &body)).unwrap_err();
        assert!(
            error.message.contains("one terminal") && error.message.contains("synchronous"),
            "{error}"
        );
    }
    for mode in ["queue", "parallel"] {
        let error =
            contract::compile(&source.replace("shape string", &format!("shape string {mode}")))
                .unwrap_err();
        assert!(error.message.contains("one terminal"), "{error}");
    }
    let shared = source.replace(
        "  view:",
        "  action other:\n    send saved = archiveCards(cards)\n  view:",
    );
    assert!(contract::compile(&shared)
        .unwrap_err()
        .message
        .contains("own mutation"));
    let unkeyed = source.replace("list:\n      for card in cards key=card:\n        ", "");
    assert!(contract::compile(&unkeyed)
        .unwrap_err()
        .message
        .contains("keyed list row"));
    contract::compile(&source.replace(send, "count = e.keys.length")).unwrap();
    for assigning in [
        source.replace(
            send,
            &format!("if count == 0:\n      saved = none\n    {send}"),
        ),
        source.replace("  view:", "  action clear:\n    saved = none\n  view:"),
    ] {
        let error = contract::compile(&assigning).unwrap_err();
        assert!(error.message.contains("own mutation"), "{error}");
    }
    session.set_contract_overlay(path, source.replace(" press=archive", ""));
    let errors = session
        .check_target(path, Some("android"), &mut Default::default())
        .err()
        .expect("unused list action");
    assert!(errors.iter().any(|e| e.message.contains("ListActionEvent")));
    let styled = source.replace("        button", "        row:\n          button").trim_end().to_owned() + " background-color=\"-exact-system-red\":\n            :disabled:\n              opacity=0.5\n";
    session.set_contract_overlay(path, styled.clone());
    session
        .check_target(path, Some("ios"), &mut Default::default())
        .unwrap();
    assert!(!contract::compile_warned(&styled)
        .1
        .iter()
        .any(|w| w.id == "lower-state-dead"));
    let nested = source.replace(
        "        button",
        r#"        scroll height=68 swipeContent="row" swipeTrailing="archive":
          row id="row"
          for item in cards key=item:
            button"#,
    );
    assert!(contract::compile(&nested)
        .unwrap_err()
        .message
        .contains("keyed list row"));
}

#[test]
fn a_forwarded_list_action_withdraws_and_renews_the_delete_request() {
    use exact_engine_api::{Engine, Reply, Verdict, Viewport};
    use exact_kernel_style::PropId;
    let source = r#"source archiveCards(keys: string[]) -> string:
  url "https://example.invalid/archive"
  method "POST"
  body json
component App:
  mutation saved as shape string
  action archive(e: ListActionEvent):
    send saved = archiveCards(e.keys)
  view:
    list listStyle="inset-grouped" height=200:
      for sectionKey in ["S"] key=sectionKey:
        section:
          for card in ["B"] key=card:
            Card(onDelete=archive)
component Card:
  props:
    onDelete: action
  view:
    row delete=onDelete testId="card":
      text "B"
      button "Also" press=onDelete testId="also"
"#;
    let unkeyed = source.replace("          for card in [\"B\"] key=card:\n  ", "");
    assert!(contract::compile(&unkeyed)
        .unwrap_err()
        .message
        .contains("keyed list row"));
    let plan = contract::compile(source).unwrap();
    let close = plan
        .bindings
        .iter()
        .find(|b| b.kind == exact_plan::BindingKind::Prop && b.id == PropId::ScrollLeft as u16)
        .unwrap()
        .expr;
    let mut engine = super::exact_runner::from_plan_viewport(
        plan,
        1,
        Viewport {
            width: 390.,
            height: 600.,
            font: 16.,
        },
    )
    .unwrap();
    engine.open("/").unwrap();
    let closed = |engine: &exact_core_engine::CoreEngine| {
        let styles = engine.style_snapshot().unwrap();
        let row = styles
            .view_node(styles.find_views_by_test_id("card")[0])
            .unwrap();
        styles.eval_at_view(row.parent.unwrap(), close).unwrap()
    };
    for button in ["card-delete", "also"] {
        assert_eq!(closed(&engine), Value::some(Value::Number(0.)));
        engine
            .dispatch_test_id_event(button, exact_plan::EventKind::Press, None)
            .unwrap();
        assert_eq!(closed(&engine), Value::Option(None));
        let [work] = engine.take_work().try_into().ok().expect("one request");
        assert_eq!(work.body, br#"{"keys":["B"]}"#);
        let failed = Reply::Response {
            status: 500,
            headers: vec![],
            body: vec![],
        };
        assert_eq!(engine.deliver(&work.capability, failed), Verdict::Accepted);
        assert_eq!(closed(&engine), Value::some(Value::Number(0.)));
    }
}

#[test]
fn restart_session_ends_the_expanded_action_on_each_branch() {
    let source = r#"routes nav:
  home "/"
  login "/login"
component App:
  state ok = true
  state chosen = some("A")
  action signOut:
    restartSession(path("login"))
  action forward:
    signOut()
  action leave:
    BODY
  view:
    button "Leave" press=leave
"#;
    for body in [
        "signOut()",
        "forward()",
        "if ok:\n      restartSession(path(\"login\"))\n    else:\n      blur()",
        "if ok:\n      forward()",
        "match chosen:\n      some(name):\n        blur()\n      none:\n        restartSession(path(\"login\"))",
        "match chosen:\n      some(name):\n        signOut()\n      none:\n        blur()",
    ] {
        contract::compile(&source.replace("BODY", body)).unwrap();
        let invalid = source.replace("BODY", &format!("{body}\n    blur()"));
        let error = contract::compile(&invalid).expect_err(body);
        assert_eq!(error.id, "type-restart-session", "{error}");
    }
}

#[test]
fn shared_action_calls_survive_compaction_and_deep_forwarding() {
    let mut source = String::from("component App:\n  view:\n    Counter()\ncomponent Counter:\n  state count = 0\n  action unused:\n    count = 99\n  action add(v0: number):\n");
    for i in 1..=15 {
        source += &format!("    let v{i} = v{} + 1\n", i - 1);
    }
    source += "    count = count + v15\n  action step0(n: number):\n    add(n)\n";
    for i in 1..=20 {
        source += &format!("  action step{i}(n: number):\n    step{}(n + 1)\n", i - 1);
    }
    source += "  view:\n    button \"Go\" press=step20(2) testId=\"go\"\n";
    let plan = Plan::decode(&contract::compile_inline(&source).unwrap().encode()).unwrap();
    assert!(plan.component_use_actions.is_empty());
    let mut runner = boot(plan.clone());
    press(&mut runner, "go");
    assert_eq!(runner.slot("count#1"), Some(&Value::Number(37.)));
    let tap = plan.action(plan.handlers[0].action);
    assert!(instructions(plan.code(tap.body)).any(|op| op.unwrap().op == Opcode::CallActionProp));
    assert!(!plan
        .actions
        .iter()
        .any(|a| plan.str(a.name).starts_with("unused")));
}

/// Statements that make an action long enough to share.
fn padding() -> String {
    (0..16).map(|i| format!("    let n{i} = {i}\n")).collect()
}

#[test]
fn a_shared_action_takes_a_number_that_no_state_can_hold() {
    let source = format!(
        "component App:\n  state count = 0\n  state seen = \"\"\n  action inner(v: number):\n{0}    seen = v > 3 ? \"large\" : \"small\"\n  action add(v: number):\n{0}    inner(v * 2)\n  action go:\n    add(1 / count)\n  view:\n    button \"Go\" press=go testId=\"go\"\n",
        padding()
    );
    let mut runner = boot(contract::compile(&source).unwrap());
    press(&mut runner, "go");
    assert_eq!(runner.slot("seen"), Some(&Value::str("large")));
}

/// Hosts and tools read these from the body of the handler.
#[test]
fn commands_requests_and_events_stay_in_the_handler() {
    let shares = |parameter: &str, statement: &str| {
        let source = format!(
            r#"source rows() -> string[]:
  url "https://example.com/rows"
source save(id: string) -> string:
  url "https://example.com/save/{{id}}"
  method "POST"
component App:
  state count = 0
  mutation saved as shape string
  resource items = rows() as shape string[] else empty()
  action far({parameter}):
{}{statement}  action go({parameter}):
    far({})
  view:
    column:
      button "Go" press=go testId="go"
      text items.length
      text (saved ?? "")
"#,
            padding(),
            parameter.split(':').next().unwrap()
        );
        let plan = contract::compile(&source).unwrap();
        let go = plan.action(plan.handlers[0].action);
        let called =
            instructions(plan.code(go.body)).any(|op| plan.direct_call(&op.unwrap()).is_some());
        called
    };
    assert!(shares("", "    count = 1\n"));
    for (parameter, statement) in [
        ("", "    send saved = save(\"a\")\n"),
        ("", "    saved = none\n"),
        ("", "    refresh items\n"),
        ("", "    haptic(\"success\")\n"),
        ("e: MouseEvent", "    count = e.detail\n"),
    ] {
        assert!(!shares(parameter, statement), "{statement}");
    }
}

#[test]
fn a_saved_event_keeps_the_fields_that_a_called_action_reads() {
    let source = format!(
        r#"component App:
  state seen: FocusEvent[] = []
  state inside = false
  action keep(e: FocusEvent):
    seen = seen.concat([e])
  action inspect(e: FocusEvent):
{}    inside = e.within
  action enter(e: FocusEvent):
    inspect(e)
  view:
    column focusin=keep:
      for s in seen key=s.target:
        button "Enter" press=enter(s)
      text `${{inside}}`
"#,
        padding()
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/form.contract");
    let (plan, map) = contract::SourceMap::compile_path_source_capturing(
        &path,
        &source,
        contract_lower::CaptureSites::Admission,
    )
    .unwrap();
    let map = map.unwrap();
    let read = &map.event_fields()["FocusEvent.within"];
    for name in ["keep", "enter"] {
        let id = plan.actions.iter().position(|a| plan.str(a.name) == name);
        assert!(
            read.actions
                .contains(&exact_plan::ActionsId(id.unwrap() as u32)),
            "{name}"
        );
    }
}

/// `run` calls the 60 statements of `move` from each arm.
fn dispatcher(arms: usize, component: &str, first: &str) -> String {
    let steps: String = (1..59)
        .map(|i| format!("    let v{i} = v{} + 1\n", i - 1))
        .collect();
    let arms: String = (1..=arms)
        .map(|i| format!("    if k == \"c{i}\":\n      move({i})\n"))
        .collect();
    format!("component {component}:\n  state n = 0\n  action move(v0: number):\n{first}{steps}    n = v58\n  action run(k: string):\n{arms}  view:\n    column keydown=run testId=\"keys\":\n      text `${{n}}`\n")
}

fn key(runner: &mut Runner, at: usize, name: &str) {
    let node = runner.kernel().find_by_test_id("keys")[at];
    let view = runner.kernel().node_by_key(node).unwrap().id;
    runner.dispatch(view, Event::key(name)).unwrap();
}

#[test]
fn an_action_can_call_a_large_shared_one_from_many_arms() {
    // The copies would be 1,240 and 6,200 statements.
    let sizes = [2, 20, 100].map(|arms| {
        let plan = contract::compile(&dispatcher(arms, "App", "")).unwrap();
        let bytes = plan.encode().len();
        let mut runner = boot(plan);
        for arm in [arms, 1] {
            key(&mut runner, 0, &format!("c{arm}"));
            assert_eq!(runner.slot("n"), Some(&Value::Number(arm as f64 + 58.)));
        }
        bytes
    });
    let arm = (sizes[2] - sizes[1]) / 80;
    assert!(arm < 50, "each arm holds a copy: {sizes:?}");

    // One use or two: each instance has its own state.
    for uses in [1, 2] {
        let child = dispatcher(20, "Pad", "");
        let source = format!(
            "component App:\n  view:\n    column:\n{}{child}",
            "      Pad()\n".repeat(uses)
        );
        let mut runner = boot(contract::compile(&source).unwrap());
        key(&mut runner, uses - 1, "c20");
        assert_eq!(runner.slot(&format!("n#{uses}")), Some(&Value::Number(78.)));
    }
}

#[test]
fn a_call_that_is_copied_counts_every_statement() {
    let haptic = "    haptic(\"success\")\n";
    contract::compile(&dispatcher(16, "App", haptic)).unwrap();
    let error = contract::compile(&dispatcher(20, "App", haptic)).unwrap_err();
    assert_eq!(error.id, "syntax-call-size");
    assert_eq!(error.message, "`run` holds 1240 statements. The limit is 1024. The 20 calls to `move` add 60 each. Select the argument with `match` and call `move` once when a case matches. A call to an action of at least 16 statements and parameters counts as one if that action only writes state. It is still copied if it leads a chain of more than eight actions, or if a parameter of it or a state can hold a keyboard, mouse, pointer or focus event.");

    // Updates of one record merge into the caller, which opens the calls that make them.
    let steps: String = (0..60).map(|i| format!("    let n{i} = {i}\n")).collect();
    let [mut shape, mut state, mut actions, mut calls] = [const { String::new() }; 4];
    for i in 0..20 {
        shape = format!("{shape}  f{i}: number,\n");
        state = format!("{state}{}f{i}=0", if i == 0 { "" } else { ", " });
        actions = format!("{actions}  action set{i}:\n{steps}    r = r with {{ f{i}: 1 }}\n");
        calls = format!("{calls}    set{i}()\n");
    }
    let source = format!(
        "type R = {{\n{shape}}}\ncomponent App:\n  state r = R({state})\n{actions}  action go:\n{calls}  view:\n    button \"Go\" press=go\n"
    );
    let error = contract::compile(&source).unwrap_err();
    assert_eq!(error.id, "syntax-call-size", "{error}");
    assert!(
        error.message.contains("Update the record in one place."),
        "{error}"
    );
}

#[test]
fn an_action_without_calls_can_have_any_length() {
    let steps = "    n = 1\n".repeat(1025);
    for (uses, other) in [
        (1, ""),
        (1, "  action b:\n    c()\n  action c:\n    n = 2\n"),
        (2, ""),
    ] {
        let source = format!(
            "component App:\n  view:\n    column:\n{}component Pad:\n  state n = 0\n  action a:\n{steps}{other}  view:\n    button \"Go\" press=a\n",
            "      Pad()\n".repeat(uses)
        );
        let plan = contract::compile(&source).unwrap();
        // Two uses of the component still share its one body.
        assert!(plan.encode().len() < 20_000, "{}", plan.encode().len());
    }
}

#[test]
fn calls_to_a_shared_action_that_pass_too_much_name_it() {
    let refusal = |arms: usize, params: &str, args: &str| {
        let steps: String = (0..16).map(|i| format!("    let v{i} = {i}\n")).collect();
        let arms: String = (0..arms)
            .map(|i| format!("    if k == \"c{i}\":\n      move({args})\n"))
            .collect();
        let source = format!("component App:\n  state n = 0\n  action move({params}):\n{steps}    n = a\n  action run(k: string):\n{arms}  view:\n    column keydown=run:\n      text `${{n}}`\n");
        let error = contract::compile(&source).unwrap_err();
        assert_eq!(error.id, "syntax-call-size");
        let line = source.lines().nth(error.span.line as usize - 2).unwrap();
        (error.message, line.trim().to_string())
    };
    let (message, line) = refusal(400, "a: number, b: number, c: number", "1, 2, 3");
    assert!(message.starts_with("`run` holds 1200 argument bindings. The limit is 1024. The 400 calls to `move` add 3 each. Call `move` from fewer places or pass fewer arguments."), "{message}");
    assert_eq!(line, "if k == \"c341\":");
    let (message, line) = refusal(600, "a: number", "1");
    assert!(message.starts_with("`run` holds 1200 statements. The limit is 1024. The 600 calls to `move` add 1 each. Select the argument with `match`"), "{message}");
    assert_eq!(line, "if k == \"c424\":");
}

#[test]
fn the_locals_of_merged_record_updates_are_not_counted() {
    let types: String = (0..22).map(|i| format!("  f{i}: number,\n")).collect();
    let fields: Vec<_> = (0..22).map(|i| format!("f{i}=0")).collect();
    let fields = fields.join(", ");
    let steps: String = (0..60).map(|i| format!("    let v{i} = {i}\n")).collect();
    let own: String = (0..1010).map(|i| format!("    let w{i} = {i}\n")).collect();
    // Out of declaration order, so each merged field needs a local.
    let updates: String = (0..4)
        .rev()
        .map(|g| {
            let fields: Vec<_> = (0..5).map(|i| format!("f{}: m", g * 5 + i)).collect();
            format!("    r = r with {{ {} }}\n", fields.join(", "))
        })
        .collect();
    let params: Vec<_> = (0..8).map(|i| format!("p{i}: number")).collect();
    let sets: String = (20..22)
        .map(|i| {
            format!(
                "  action set{i}({}):\n    r = r with {{ f{i}: p7 }}\n",
                params.join(", ")
            )
        })
        .collect();
    // `go` has 1,017 statements and calls `move`, whose copy would pass the limit. Merging its
    // updates of `r` adds 22 locals for fields and 16 for parameters.
    let args = "1, 2, 3, 4, 5, 6, 7, 8";
    let source = format!("type R = {{\n{types}}}\ncomponent App:\n  state n = 0\n  state m = 2\n  state r = R({fields})\n  action move(by: number):\n{steps}    n = by\n{sets}  action go:\n{own}    move(1)\n    set21({args})\n    set20({args})\n{updates}  view:\n    button \"Go\" press=go\n");
    contract::compile(&source).unwrap();
}

#[test]
fn a_chain_of_eight_large_actions_is_shared() {
    let steps: String = (0..16).map(|i| format!("    let v{i} = {i}\n")).collect();
    let arms: String = (0..60)
        .map(|i| format!("    if k == \"c{i}\":\n      a0()\n"))
        .collect();
    let compile = |actions: usize| {
        let chain: String = (0..actions - 1)
            .map(|i| format!("  action a{i}:\n{steps}    a{}()\n", i + 1))
            .collect();
        contract::compile(&format!("component App:\n  state n = 0\n{chain}  action a{}:\n{steps}    n = 1\n  action run(k: string):\n{arms}  view:\n    column keydown=run:\n      text `${{n}}`\n", actions - 1))
    };
    compile(8).unwrap();
    assert_eq!(compile(9).unwrap_err().id, "syntax-call-size");
}

#[test]
fn props_that_a_called_action_reads_do_not_count_as_arguments() {
    let steps: String = (0..210)
        .map(|i| format!("    if k == {i}:\n      add()\n"))
        .collect();
    // Each call of `add` captures five props.
    let child = format!("component Pad:\n  props:\n    a: number\n    b: number\n    c: number\n    d: number\n    e: number\n  state n = 0\n  action add:\n    n = a + b + c + d + e\n  action go(k: number):\n{steps}  view:\n    button press=go(3) testId=\"go\":\n      text `${{n}}` testId=\"n\"\n");
    let call = "Pad(a=m, b=m, c=m, d=m, e=m)";
    for uses in [
        call.to_owned(),
        format!("{call}\n      {call}"),
        format!("{call} key=m"),
    ] {
        let source = format!("component App:\n  state m = 1\n  action up:\n    m = m + 1\n  view:\n    column:\n      {uses}\n      button \"Up\" press=up testId=\"up\"\n{child}");
        let mut runner = boot(contract::compile(&source).unwrap());
        press(&mut runner, "up");
        press(&mut runner, "go");
        let kernel = runner.kernel();
        let text = kernel.node_by_key(kernel.find_by_test_id("n")[0]).unwrap();
        let drawn = (text.props.iter()).any(
            |(_, v)| matches!(v, exact_kernel_style::PropValue::Str(s) if s.to_string() == "10"),
        );
        assert!(drawn, "{uses}");
    }
}

#[test]
fn a_component_with_a_key_counts_what_its_one_body_holds() {
    let app = |pad: &str| {
        format!("component App:\n  state id = \"a\"\n  state n = 0\n  action other:\n    id = \"b\"\n  action move(v0: number):\n{}    n = v0\n  view:\n    column:\n      {pad} key=id\n      button \"Other\" press=other\n", padding())
    };
    // The body calls the action that a prop names.
    let arms: String = (1..=100)
        .map(|i| format!("    if k == \"c{i}\":\n      go({i})\n"))
        .collect();
    let source = format!("{}component Pad:\n  props:\n    go: action(number)\n  action run(k: string):\n{arms}  view:\n    column keydown=run testId=\"keys\":\n      text \"Keys\"\n", app("Pad(go=move)"));
    let mut runner = boot(contract::compile(&source).unwrap());
    key(&mut runner, 0, "c100");
    assert_eq!(runner.slot("n"), Some(&Value::Number(100.)));

    // It copies an action of its own component. A task in a repeated row needs the frame too.
    let pad = dispatcher(20, "Pad", "");
    let task = "  action late:\n    n = 5\n  task tick when n == 1:\n    after(10, late)\n";
    let row = "component App:\n  view:\n    column:\n      for id in [\"a\", \"b\"] key=id:\n        Pad()\n";
    for source in [
        app("Pad()") + &pad,
        row.to_owned() + &pad.replace("  view:\n", &format!("{task}  view:\n")),
    ] {
        let error = contract::compile(&source).unwrap_err();
        assert_eq!(error.id, "syntax-call-size", "{error}");
        for part in ["The 20 calls to `move` add 59 each.", "as one with `key=`"] {
            assert!(error.message.contains(part), "{error}");
        }
    }
}

#[test]
fn every_use_of_a_component_counts_toward_the_expanded_statements() {
    let compile = |uses: usize| {
        let child = dispatcher(100, "Pad", "");
        contract::compile(&format!(
            "component App:\n  view:\n    column:\n{}{child}",
            "      Pad()\n".repeat(uses)
        ))
    };
    compile(2).unwrap();
    let error = compile(3).unwrap_err();
    assert_eq!(error.id, "syntax-call-size");
    assert!(error.message.starts_with("`run` expands to 6100 statements. With the actions before it that expand past 1024, that makes 18300. The limit is 16384. Each use of a component counts. The 100 calls to `move` add 59 each."), "{error}");
}

#[test]
fn branches_that_choose_a_field_count_the_calls_in_their_arms() {
    let compile = |fields: usize| {
        let list = |f: &dyn Fn(usize) -> String| (0..fields).map(f).collect::<String>();
        let steps: String = (0..60).map(|i| format!("    let v{i} = {i}\n")).collect();
        let init: Vec<_> = (0..fields).map(|i| format!("f{i}=0")).collect();
        contract::compile(&format!(
            "type R = {{\n{}}}\ncomponent App:\n  state r = R({})\n{}  action go(k: bool):\n{}  view:\n    button \"Go\" press=go(true)\n",
            list(&|i| format!("  f{i}: number,\n")),
            init.join(", "),
            list(&|i| format!("  action set{i}(by: number):\n{steps}    r = r with {{ f{i}: by }}\n")),
            list(&|i| format!("    if k:\n      set{i}(1)\n    else:\n      set{i}(2)\n")),
        ))
    };
    compile(8).unwrap();
    assert_eq!(compile(20).unwrap_err().id, "syntax-call-size");
}
