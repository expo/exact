use super::Host;

#[test]
fn seeded_button_hosts_link_the_configuration_and_read_overrides_with_native_hints() {
    let plan = contract::compile("component App:\n  view:\n    button \"Save\"\n").unwrap();
    let config = crate::root().join("apple/glass/ButtonConfiguration.swift");
    for (host, button, face) in [
        (Host::default().native_hints(), false, false),
        (Host::default().button(), true, false),
        (Host::default().button().native_hints(), true, true),
    ] {
        let b = host.emit(&plan).unwrap();
        assert_eq!(b.required_sources.contains(&config), button);
        assert_eq!(b.swift.contains("func sceneButtonFace("), face);
    }
}

#[test]
fn seeded_authored_opacity_keeps_the_fallback_until_the_host_links_its_renderer() {
    let plan =
        contract::compile("component App:\n  view:\n    text \"Quiet\" opacity=0.6\n").unwrap();
    for (host, fallback) in [
        (Host::default(), true),
        (Host::default().visual_effects(), false),
    ] {
        let bindings = host.emit(&plan).unwrap();
        let constructor = "exact_clock_shown_create_styled_inputs_dialogs(";
        assert!(bindings.swift.contains(constructor));
        assert_eq!(
            bindings.swift.contains("func applyNativeAppearances("),
            fallback
        );
    }
}

#[test]
fn seeded_password_capture_uses_the_same_entry_in_c_and_swift() {
    let plan = contract::compile(
        "component App:\n  view:\n    input type=\"password\" aria-label=\"Password\"\n",
    )
    .unwrap();
    let entry = "exact_clock_shown_text_with_capture(";
    for (host, fields) in [(Host::default(), false), (Host::default().field(), true)] {
        let bindings = host.emit(&plan).unwrap();
        assert_eq!(bindings.header.contains(entry), fields);
        assert_eq!(bindings.swift.contains(entry), fields);
        assert_eq!(bindings.swift.contains("composingFields"), fields);
    }
}

#[test]
fn seeded_host_commands_work_with_a_plan_that_has_no_commands_yet() {
    let plan = contract::compile("component App:\n  view:\n    text \"Ready\"\n").unwrap();
    for (host, command_drain) in [
        (Host::default(), false),
        (Host::default().command_drain(), true),
    ] {
        let bindings = host.emit(&plan).unwrap();
        let entry = "exact_clock_shown_acknowledge_host_commands";
        assert_eq!(bindings.header.contains(entry), command_drain);
        assert_eq!(bindings.swift.contains(entry), command_drain);
        let file = crate::root().join("apple/swift/FieldCommands.swift");
        assert_eq!(bindings.required_sources.contains(&file), command_drain);
    }
}

#[test]
fn seeded_capture_keys_can_select_and_replace_text_in_a_named_field() {
    let plan = contract::compile(
        r#"component App:
  state text = "Draft"
  action edit(value: string):
    text = value
  action find(key: string):
    if key=="f":
      selectText("query")
      setRangeText("query", "New")
  view:
    column keycapture=find:
      input id="query" aria-label="Search" value=text input=edit
"#,
    )
    .unwrap();
    let field = Host::default().field().field_keys();
    for partial in [Host::default().field(), Host::default().command_drain()] {
        assert!(partial.emit(&plan).is_err());
    }
    let bindings = field.command_drain().emit(&plan).unwrap();
    let receiver = "exact_clock_shown_install_key_receiver";
    assert!(bindings.header.contains(receiver));
    assert!(bindings.swift.contains(receiver));
    let expected = [
        "apple/selection/TextReplacement.swift",
        "apple/swift/ReplaceText.swift",
        "apple/swift/SelectEditorText.swift",
        "apple/swift/FieldCommands.swift",
    ];
    assert_eq!(
        bindings.required_sources,
        expected.map(|p| crate::root().join(p))
    );
}

#[test]
fn seeded_gesture_commits_require_a_bridge_even_before_the_first_handler() {
    let plan = contract::compile("component App:\n  view:\n    text \"Ready\"\n").unwrap();
    assert!(Host::default().gesture_commits().emit(&plan).is_err());
    let linked = Host::default()
        .native_hints()
        .gestures()
        .gesture_commits()
        .emit(&plan)
        .unwrap();
    assert!(linked.swift.contains("func dispatchGestureCommit("));
    assert!(!linked.gesture_header.is_empty());
    for file in [
        "motion/GestureEvents.swift",
        "motion/NoReorder.swift",
        "haptics/HapticFeedback.swift",
    ] {
        assert!(
            linked
                .required_sources
                .contains(&crate::root().join("apple").join(file)),
            "{file}"
        );
    }
}

#[test]
fn seeded_a_long_press_needs_a_native_receiver() {
    let plan = contract::compile(
        r#"component App:
  state holds = 0
  action hold:
    holds = holds + 1
  view:
    column gesture="long-press" longpress=hold:
      text "Hold"
"#,
    )
    .unwrap();
    let bridge = || Host::default().gestures().native_hints();
    assert!(bridge().emit(&plan).is_err());
    assert!(bridge().gesture_commits().emit(&plan).is_ok());
}

#[test]
fn seeded_layout_pans_install_native_input_without_a_commit_dispatcher() {
    let pan = || Host::default().layout_pan().transform().native_hints();
    let compile = |extra| {
        contract::compile(&format!(
            r#"component App:
  state x = 0
  action shift(dx: number, dy: number):
    x = x + dx
  action reset:
    x = 0
  view:
    column pan=shift panrelease=shift pancancel=reset:
      {extra}
"#
        ))
        .unwrap()
    };
    let direct = compile("view");
    let bindings = pan().emit(&direct).unwrap();
    assert!(bindings.gesture_header.is_empty());
    assert!(bindings.required_sources.is_empty());
    assert!(bindings.swift.contains("return LayoutPan"));
    assert!(!bindings.swift.contains("dispatchGestureCommit"));
    let receiver = "exact_clock_shown_install_gesture_receiver";
    assert!(bindings.header.contains(receiver));
    assert!(bindings.swift.contains(&format!("{receiver}(session)")));
    let bridge = Host::default().native_hints().gestures().gesture_commits();
    for (partial, remedy) in [
        (bridge.transform(), "layout_pan()"),
        (Host::default().layout_pan().transform(), "native_hints()"),
        (Host::default().layout_pan().native_hints(), "transform()"),
    ] {
        let error = partial.emit(&direct).err().unwrap();
        assert!(error.to_string().contains(remedy), "{error}");
    }
    for child in [
        r#"view gesture="long-press" longpress=reset"#,
        r#"view gesture="pan(x)" panrelease=shift"#,
    ] {
        let mixed = compile(child);
        assert!(pan().emit(&mixed).is_err());
        assert!(pan().gestures().emit(&mixed).is_err(), "{child}");
        let both = pan().gestures().gesture_commits().emit(&mixed).unwrap();
        assert!(both.swift.contains("func dispatchGestureCommit("));
        assert!(both.swift.contains("return LayoutPan"));
    }
    let passive = compile(r#"view gesture="pan(x)""#);
    let bindings = pan().gestures().emit(&passive).unwrap();
    assert!(!bindings.swift.contains("dispatchGestureCommit"));
}

#[test]
fn seeded_pan_companions_follow_the_axis_and_selectable_text() {
    let plan = contract::compile(
        r#"component App:
  state x = 0
  action shift(dx: number, dy: number):
    x = x + dx
  view:
    column pan=shift touch-action="pan-y":
      text "Word" user-select="text"
"#,
    )
    .unwrap();
    let bindings = Host::default()
        .layout_pan()
        .transform()
        .native_hints()
        .emit(&plan)
        .unwrap();
    for file in ["AxisLayoutPan.swift", "PanSelection.swift"] {
        assert!(
            bindings.required_sources.iter().any(|s| s.ends_with(file)),
            "{file}"
        );
    }
}

#[test]
fn seeded_tap_handlers_receive_the_requested_positions() {
    let plan = contract::compile(include_str!(
        "../../../../contract/tests/fixtures/tap-positions.contract"
    ))
    .unwrap();
    let bindings = Host::default()
        .native_hints()
        .gestures()
        .gesture_commits()
        .emit(&plan)
        .unwrap();
    assert!(bindings.swift.contains("touch.location(in: target)"));
}

#[test]
fn seeded_maxlength_installs_field_policy_for_an_input_only_editor() {
    let plan = contract::compile(
        r#"component App:
  state text = ""
  action edit(next: string):
    text = next
  view:
    input value=text input=edit maxlength=4 aria-label="Draft"
"#,
    )
    .unwrap();
    let field = || Host::default().field().field_input();
    let linked = field().native_hints().emit(&plan).unwrap();
    assert!(linked
        .swift
        .contains("exact_clock_shown_install_field_policy(session)"));
    assert!(linked
        .required_sources
        .iter()
        .any(|p| p.ends_with("FieldLength.swift")));
    assert!(field().emit(&plan).is_err());
}
