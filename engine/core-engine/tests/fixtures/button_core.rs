use exact_plan::Plan;

pub fn plans(focus_commands: bool, pointer_handlers: bool) -> [Plan; 2] {
    let mut src = include_str!("button-core-hierarchy.contract").to_owned();
    if focus_commands {
        src = src
            .replace(
                "  // FIELD_CMDS",
                r#"  action focusA:
    focus("btn-a")
  action blurA:
    blur("btn-a")"#,
            )
            .replace(
                "      // CMD_BUTTONS",
                r#"      button "FocusA" testId="cmd-focus-a" press=focusA
      button "BlurA" testId="cmd-blur-a" press=blurA"#,
            );
    }
    if pointer_handlers {
        src = src.replace(
            "      // POINTER_HANDLERS",
            "      pointerdown=onDown\n      pointerup=onUp\n      pointercancel=onCancel",
        );
    }
    let framed = contract::compile(&src).expect("framed compile");
    let inline = contract::compile_inline(&src).expect("inline compile");
    // Two standalone indicators must not mask an inlined use inside the button.
    for (name, count) in [("ButtonCore", 5), ("LoadingIndicatorCore", 3)] {
        let uses = framed
            .component_uses
            .iter()
            .filter(|u| framed.str(framed.component_def(u.def).name) == name);
        assert_eq!(uses.count(), count, "{name} uses");
    }
    assert!(inline.component_defs.is_empty());
    [framed, inline]
}
