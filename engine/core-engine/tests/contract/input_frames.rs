use super::*;
#[cfg(all(exact_native, not(exact_core_no_std)))]
use exact_scene::{NativeEvent, Target};

#[cfg(all(exact_native, not(exact_core_no_std)))]
#[test]
fn native_actions_read_the_most_recently_displayed_frame() {
    let plan = contract::compile(r#"component App:
  state lines = ["a", "b"]
  state extent = 108
  state seen = 0
  action measure():
    let box = frame("sample")
    seen = box.width
    extent = extent + 24
  action hot(key: string, event: KeyboardEvent):
    measure()
  action drop(item: string, before: option<string>):
    measure()
  view:
    column:
      column id="sample" testId="sample" width=extent height=34
      input testId="item" aria-label="Item" keydown=hot
      column height=42 testId="hold" gesture="long-press(duration=0.35)" longpress=measure
      list id="rows" testId="rows" virtualized=true reorderdrop=drop estimated-item-height=40 height=96:
        for row in lines key=row:
          box reorderFor="rows" height=40 width=40
      text (`width=${seen}`) testId="result"
"#).unwrap();
    let mut inputs = host(VIEWPORT);
    inputs.column = exact_core_plan::StyleColumn::Ios;
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, inputs).unwrap();
    engine.install_key_receiver();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    let ack = received(&mut engine, &mut scene);
    assert_eq!(engine.acknowledge(ack), Verdict::Accepted);

    for (id, kind, value, width) in [
        (
            "item",
            NativeEvent::Key,
            "PageDown\nPageDown\nfalse\nfalse",
            108,
        ),
        ("hold", NativeEvent::LongPress, "", 132),
        (
            "rows",
            NativeEvent::ReorderDrop,
            r#"["b","a","rows","rows"]"#,
            156,
        ),
    ] {
        let sample = find(&mut engine, "sample").unwrap();
        assert_eq!(scene.item(sample).unwrap().node.width, width as f32);
        let node = find(&mut engine, id).unwrap();
        let generation = scene.item(node).unwrap().node.generation;
        let event = Event::Native {
            target: Target::new(scene.header.revision, node, generation),
            kind,
            request: 0,
            value: value.into(),
        };
        assert_eq!(engine.post(event), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        let ack = received(&mut engine, &mut scene);
        assert_eq!(engine.acknowledge(ack), Verdict::Accepted);
        let result = find(&mut engine, "result").unwrap();
        assert_eq!(
            scene.row::<Text>(result).unwrap().1,
            format!("width={width}"),
            "{id}"
        );
    }
}

#[test]
fn seeded_mouse_press_replays_only_the_shown_target_and_retains_the_release() {
    let source = r#"component App:
  state result = ""
  action pick(id: string, e: MouseEvent):
    result = `${id} ${e.clientX} ${e.clientY} ${e.shiftKey} ${e.ctrlKey}`
  view:
    button "Open" testId="open" press=pick("day")
"#;
    let plan = contract::compile(source).unwrap();
    let boot = || {
        let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        present(&mut engine, &mut scene);
        (engine, scene)
    };
    let (mut engine, scene) = boot();
    let node = find(&mut engine, "open").unwrap();
    let generation = scene.item(node).unwrap().node.generation;
    let mouse = |x, y, modifiers| Event::MousePress {
        node,
        release: exact_engine_api::MouseRelease {
            client: [x, y],
            border: None,
            modifiers,
            detail: 1,
        },
    };
    let shown = |generation, event| Event::Shown {
        revision: scene.header.revision,
        generation,
        input: Box::new(event),
    };
    for bad in [
        mouse(f32::NAN, 0., 0),
        mouse(1., f32::INFINITY, 0),
        mouse(0., 1., 48),
        exact_engine_api::MouseRelease {
            client: [1., 2.],
            border: Some([f32::NAN, 1.]),
            modifiers: 0,
            detail: 1,
        }
        .press(node),
        Event::MousePress {
            node,
            release: exact_engine_api::MouseRelease {
                client: [0., 0.],
                border: None,
                modifiers: 0,
                detail: 0,
            },
        },
    ] {
        assert_eq!(engine.post(shown(generation, bad)), Verdict::AppRefused);
    }
    #[cfg(all(exact_native, exact_press_detail, not(exact_core_no_std)))]
    {
        use exact_engine_api::ShownInputs;
        // An account's view posts native actions with the identity of the session that it shows.
        let (mut account, _) = boot();
        let identity = account.shown_identity();
        let revision = scene.header.revision;
        let tap = Event::Native {
            target: Target::new(revision, node, generation),
            kind: NativeEvent::Activate,
            request: 0,
            value: "12.5,18,1,1,6,9".into(),
        };
        for (generation, verdict) in [
            (generation + 1, Verdict::Dropped),
            (generation, Verdict::Accepted),
        ] {
            assert_eq!(
                account.post_shown(identity, revision, generation, tap.clone()),
                Verdict::Queued
            );
            assert_eq!(account.run(), verdict);
        }
        assert!(!account.turns(1)[0].writes.is_empty());
    }
    let event = mouse(12.5, 18., 1);
    assert_eq!(
        engine.post(shown(generation + 1, event.clone())),
        Verdict::Queued
    );
    assert_eq!(engine.run(), Verdict::Dropped);
    assert!(engine.turns(1).is_empty());
    let input = shown(generation, event);
    assert_eq!(engine.post(input.clone()), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    let turn = engine.turns(1).pop().unwrap();
    assert_eq!(turn.cause, exact_engine_api::Cause::Event(input));
    assert!(!turn.writes.is_empty());
    let exact_engine_api::Cause::Event(recorded) = turn.cause else {
        unreachable!()
    };
    let (mut replay, _) = boot();
    assert_eq!(replay.post(recorded), Verdict::Queued);
    assert_eq!(replay.run(), Verdict::Accepted);
    assert_eq!(replay.turns(1)[0].writes, turn.writes);
}

#[cfg(all(exact_native, not(exact_core_no_std)))]
#[test]
fn seeded_mouse_press_undoes_scroll_and_transforms_before_subtracting_the_border() {
    let source = r#"component App:
  state point = ""
  action mark(e: MouseEvent):
    point = `${round(e.offsetX)},${round(e.offsetY)} @ ${e.clientX},${e.clientY}`
  view:
    column:
      scroll width=100 height=80 scale=0.5 translate="10% 25%" testId="port":
        button "Chart" appearance="none" width=40 height=20 box-sizing="border-box" border-width=2 border-color="red" border-style="solid" rotate="90deg" testId="chart" press=mark
        column height=240
      text point testId="point"
"#;
    let plan = contract::compile(source).unwrap();
    let mut inputs = host(VIEWPORT);
    inputs.column = exact_core_plan::StyleColumn::Ios;
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, inputs).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    let port = find(&mut engine, "port").unwrap();
    engine.post(Event::Scroll {
        node: port,
        motion: exact_engine_api::ScrollMotion::Offset(8.),
        position: None,
    });
    assert_eq!(engine.run(), Verdict::Accepted);
    // (24, 6) rotates to (24, 14), scrolls to (24, 6), then scales about (50, 40).
    let node = find(&mut engine, "chart").unwrap();
    engine.post(Event::MousePress {
        node,
        release: exact_engine_api::MouseRelease {
            client: [47., 43.],
            border: None,
            modifiers: 0,
            detail: 1,
        },
    });
    assert_eq!(engine.run(), Verdict::Accepted);
    present(&mut engine, &mut scene);
    let point = find(&mut engine, "point").unwrap();
    assert_eq!(scene.row::<Text>(point).unwrap().1, "22,4 @ 47,43");
    engine.post(Event::Press { node });
    assert_eq!(engine.run(), Verdict::Accepted);
    present(&mut engine, &mut scene);
    assert_eq!(scene.row::<Text>(point).unwrap().1, "0,0 @ 0,0");
}

#[cfg(all(exact_native, not(exact_core_no_std)))]
#[test]
fn a_mouse_press_undoes_each_axis_of_a_scale() {
    let source = r#"component App:
  state point = ""
  action mark(e: MouseEvent):
    point = `${round(e.offsetX)},${round(e.offsetY)}`
  view:
    column:
      button "Chart" appearance="none" width=100 height=60 scale="1 0.5" testId="chart" press=mark
      text point testId="point"
"#;
    let plan = contract::compile(source).unwrap();
    let mut inputs = host(VIEWPORT);
    inputs.column = exact_core_plan::StyleColumn::Ios;
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, inputs).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    let node = find(&mut engine, "chart").unwrap();
    let point = find(&mut engine, "point").unwrap();
    // The box is drawn 30 points high about (50, 30).
    for (y, offset) in [(30., "20,30"), (16., "20,2"), (44., "20,58")] {
        engine.post(Event::MousePress {
            node,
            release: exact_engine_api::MouseRelease {
                client: [20., y],
                border: None,
                modifiers: 0,
                detail: 1,
            },
        });
        assert_eq!(engine.run(), Verdict::Accepted);
        present(&mut engine, &mut scene);
        assert_eq!(scene.row::<Text>(point).unwrap().1, offset);
    }
}

#[cfg(all(exact_native, exact_host_appkit, not(exact_core_no_std)))]
#[test]
fn a_key_says_whether_its_handlers_prevented_the_editors_action() {
    let plan = contract::compile(
        r#"component App:
  state last = ""
  action capture(k: string):
    if k == "End":
      preventDefault()
  action field(k: string):
    last = k
    if k == "ArrowUp":
      preventDefault()
    if k == "Tab":
      stopPropagation()
  view:
    column keycapture=capture:
      input testId="search" aria-label="Search" keydown=field
      text last
"#,
    )
    .unwrap();
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.install_key_receiver();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    for (request, key, prevented) in [
        (1, "ArrowUp", true),
        (2, "ArrowDown", false),
        (3, "End", true),
        (4, "Tab", false),
    ] {
        let node = find(&mut engine, "search").unwrap();
        let generation = scene.item(node).unwrap().node.generation;
        let event = Event::Native {
            target: Target::new(scene.header.revision, node, generation),
            kind: NativeEvent::Key,
            request,
            value: format!("{key}\n{key}\nfalse\nfalse"),
        };
        assert_eq!(engine.post(event), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        assert_eq!(
            engine.take_prevented_key(),
            prevented.then_some(request),
            "{key}"
        );
        assert_eq!(engine.take_prevented_key(), None);
        present(&mut engine, &mut scene);
    }
    let node = find(&mut engine, "search").unwrap();
    let generation = scene.item(node).unwrap().node.generation;
    for (request, value, verdict) in [
        (5, "ArrowUp\nArrowUp\nfalse\nfalse", Verdict::Accepted),
        (6, "", Verdict::AppRefused),
    ] {
        let event = Event::Native {
            target: Target::new(scene.header.revision, node, generation),
            kind: NativeEvent::Key,
            request,
            value: value.into(),
        };
        assert_eq!(engine.post(event), Verdict::Queued);
        assert_eq!(engine.run(), verdict);
    }
    assert_eq!(engine.take_prevented_key(), None);
}

#[cfg(all(exact_native, exact_host_appkit, not(exact_core_no_std)))]
#[test]
fn local_commands_run_in_the_frame_that_received_the_event() {
    use exact_core_engine::{CoreEngine, HostCommand};
    use exact_engine_api::{DialogAction, DialogCommands};
    let source = r#"component App:
  state heard = ""
  action bubble(key: string):
    heard = key
  view:
    column keydown=bubble gap=12 padding=16:
      text `parent:${heard}` testId="heard"
      Item(name="one", panel="alpha")
      Item(name="two", panel="beta")
      column id="alpha" popover="manual" testId="alpha":
        text "First menu"
      column id="beta" popover="manual" testId="beta":
        text "Second menu"

component Item(name: string, panel: string):
  state last = ""
  action open:
    last = "Opened"
    showPopover(panel)
  action closePanel:
    last = "Closed"
    hidePopover(panel)
  action copy(value: string):
    last = value
    copyText(`${name}-${value}`)
  action jump:
    last = "Moved"
    scrollIntoView(`end-${name}`, block="end", behavior="instant")
  action handle(key: string):
    last = key
    if key == "x":
      preventDefault()
    if key == "y":
      stopPropagation()
  view:
    column gap=4:
      text `${name} ${last}` role="status" testId=`result-${name}`
      row gap=12:
        button "Open" press=open testId=`open-${name}` appearance="none"
        button "Close" press=closePanel testId=`close-${name}` appearance="none"
        button "Jump" press=jump testId=`jump-${name}` appearance="none"
      for value in ["a", "b"] key=value:
        row:
          button `Copy ${value}` press=copy(value) testId=`copy-${name}-${value}` appearance="none"
      input placeholder=name aria-label=name testId=`field-${name}` keydown=handle
      scroll height=60 testId=`pane-${name}`:
        view height=140
        text name id=`end-${name}` testId=name
"#;
    let shared = contract::compile(source).unwrap();
    assert_eq!(shared.component_defs.len(), 1);
    assert_eq!(shared.component_uses.len(), 2);
    for plan in [shared, contract::compile_inline(source).unwrap()] {
        let host = host(VIEWPORT);
        let links = exact_core_link::dynamic(host.column).with_clipboard_writer(true);
        let mut engine = CoreEngine::selected(plan, 1, host, links).unwrap();
        engine.install_key_receiver();
        assert!(engine.select_dialog_commands().unwrap());
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        present(&mut engine, &mut scene);
        let mut open = Vec::new();
        for (name, panel, show) in [
            ("two", "beta", true),
            ("one", "alpha", true),
            ("two", "beta", false),
            ("one", "alpha", false),
        ] {
            let button = if show { "open" } else { "close" };
            let node = find(&mut engine, &format!("{button}-{name}")).unwrap();
            assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
            assert_eq!(engine.run(), Verdict::Accepted);
            let shown = received(&mut engine, &mut scene);
            let commands = engine.acknowledge_dialogs(shown).unwrap();
            let target = find(&mut engine, panel).unwrap();
            assert_eq!(commands.len(), 1);
            assert_eq!(commands[0].target, target);
            if show {
                assert_eq!(commands[0].action, DialogAction::Show);
                open.push(target);
            } else {
                assert_eq!(commands[0].action, DialogAction::Hide);
                open.retain(|&id| id != target);
            }
            engine.set_presented_dialogs(&open);
        }
        for (name, row) in [("one", "b"), ("two", "a")] {
            let node = find(&mut engine, &format!("copy-{name}-{row}")).unwrap();
            engine.post(Event::Press { node });
            assert_eq!(engine.run(), Verdict::Accepted);
            let mut copies = Vec::new();
            engine.take_clipboard_writes(|s| copies.push(s.to_owned()));
            assert_eq!(copies, [format!("{name}-{row}")]);
            present(&mut engine, &mut scene);
            let node = find(&mut engine, &format!("jump-{name}")).unwrap();
            engine.post(Event::Press { node });
            assert_eq!(engine.run(), Verdict::Accepted);
            present(&mut engine, &mut scene);
            let commands = engine.take_acknowledged_host_commands(receipt(scene.header));
            let target = find(&mut engine, name).unwrap();
            assert!(
                matches!(commands.as_slice(), [HostCommand::Reveal(id, _)] if *id == target),
                "{commands:?}"
            );
        }
        let heard = find(&mut engine, "heard").unwrap();
        for (request, name, key) in [(1, "one", "x"), (2, "two", "y")] {
            let node = find(&mut engine, &format!("field-{name}")).unwrap();
            let target = Target::new(
                scene.header.revision,
                node,
                scene.item(node).unwrap().node.generation,
            );
            engine.post(Event::Native {
                target,
                kind: NativeEvent::Key,
                request,
                value: format!("{key}\n{key}\nfalse\nfalse"),
            });
            assert_eq!(engine.run(), Verdict::Accepted);
            assert_eq!(engine.take_prevented_key(), (key == "x").then_some(request));
            present(&mut engine, &mut scene);
            let status = find(&mut engine, &format!("result-{name}")).unwrap();
            assert_eq!(
                scene.row::<Text>(status).unwrap().1,
                format!("{name} {key}")
            );
            assert_eq!(scene.row::<Text>(heard).unwrap().1, "parent:x");
        }
    }
}

#[cfg(all(exact_native, exact_host_appkit, not(exact_core_no_std)))]
#[test]
fn a_shared_jump_targets_the_visible_tab() {
    use exact_core_engine::{CoreEngine, HostCommand};
    let source = r#"routes nav:
  tab home "/" render=build
  tab other "/other" render=build
  notfound render=build
component App:
  action pick(name: string):
    nav = select(nav, name)
  view:
    main navigationKey=`${top(nav).id}` display="flex" flex-direction="column" gap=12 height=480:
      row role="tablist":
        button "Home" role="tab" aria-controls="panel-home" aria-selected=(nav.tab == "home") press=pick("home") testId="tab-home"
        button "Other" role="tab" aria-controls="panel-other" aria-selected=(nav.tab == "other") press=pick("other") testId="tab-other"
      for t in nav.tabs key=t.name:
        column role="tabpanel" id=`panel-${t.name}` flex=1 min-height=0:
          for e in t.stack key=e.id:
            column navigationKey=`${e.id}` flex=1 min-height=0:
              Jump(name="one", tab=t.name)
              scroll height=70 testId=`pane-one-${t.name}`:
                view height=240
                text t.name id="one" testId=`end-one-${t.name}`
              Jump(name="two", tab=t.name)
              scroll height=70 testId=`pane-two-${t.name}`:
                view height=240
                text t.name id="two" testId=`end-two-${t.name}`

component Jump(name: string, tab: string):
  action go:
    scrollIntoView(name, block="end", behavior="instant")
  view:
    button name press=go testId=`jump-${name}-${tab}` appearance="none"
"#;
    let shared = contract::compile(source).unwrap();
    assert_eq!(shared.component_uses.len(), 2);
    for plan in [shared, contract::compile_inline(source).unwrap()] {
        let mut engine = CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        present(&mut engine, &mut scene);
        for (button, target) in [
            ("jump-one-home", Some("end-one-home")),
            ("tab-other", None),
            ("jump-two-other", Some("end-two-other")),
            ("tab-home", None),
            ("jump-two-home", Some("end-two-home")),
        ] {
            let node = find(&mut engine, button).unwrap();
            assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
            assert_eq!(engine.run(), Verdict::Accepted);
            let commands = if let Some(revision) = engine.take_revision().unwrap() {
                scene.apply(&revision).unwrap();
                let shown = receipt(scene.header);
                assert_eq!(engine.acknowledge(shown), Verdict::Accepted);
                engine.take_acknowledged_host_commands(shown)
            } else {
                engine.take_host_commands()
            };
            if let Some(id) = target {
                let end = find(&mut engine, id).unwrap();
                assert!(
                    matches!(commands.as_slice(), [HostCommand::Reveal(node, _)] if *node == end),
                    "{button} should reveal {id} ({end}), got {commands:?}"
                );
            }
        }
    }
}
