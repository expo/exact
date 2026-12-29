use super::*;

#[test]
fn commands_and_shortcuts_are_found_in_small_and_large_pools() {
    // A pool with more strings than bytes of code is not searched for a command.
    for large in [false, true] {
        let plan = |command: &str, keys: &str| {
            let mut plan = contract::compile(&format!(
                r#"component App:
  state keys = "Mod+H"
  action go:
    {command}
  view:
    column:
      text "openURL"
      button aria-keyshortcuts={keys} press=go:
        text "GamepadA"
"#
            ))
            .unwrap();
            while large && plan.strings.len() <= plan.code_len() {
                plan.strings.push("Label");
            }
            assert_eq!(plan.strings.len() > plan.code_len(), large);
            plan
        };
        let open = plan(r#"openURL("https://example.com")"#, "keys");
        let text = plan(r#"keys = "Mod+J""#, r#""Mod+H""#);
        assert!(calls_command(&open, "openURL") && open_url_required(&open));
        assert!(!calls_command(&text, "openURL"), "a label is no command");
        // A computed shortcut can hold any string of the plan.
        assert!(names_shortcut(&open, |keys| keys == "GamepadA"));
        assert!(!names_shortcut(&open, |keys| keys == "GamepadB"));
        assert!(!names_shortcut(&text, |keys| keys == "GamepadA"));
        assert!(names_shortcut(&text, |keys| keys.ends_with(['H', 'h'])));
    }
}
