#[test]
fn a_computed_cursor_needs_no_other_paint_or_pointer_handler() {
    for view in [
        "box cursor=shape",
        r#"box cursor=(shape == "grab" ? "pointer" : "auto")"#,
        "each word in words key=word:\n      box cursor=word",
    ] {
        let source = format!(
            r#"component App:
  state shape = "grab"
  state words = ["text", "move"]
  view:
    {view}
"#
        );
        let plan = contract::compile(&source).unwrap();
        exact_core_link::emit_appkit(&plan, false, false, true, false).unwrap();
        // The other hosts keep their own pointer and must not refuse the app.
        exact_core_link::emit_uikit(&plan, false, false, true, false).unwrap();
        exact_core_link::emit_android(&plan).unwrap();
        exact_core_link::emit(&plan).unwrap();
    }
}
