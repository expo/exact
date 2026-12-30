use super::*;

#[test]
fn staged_workspace_save_keeps_the_button_indicator_and_write() {
    let source = r#"component App:
  mutation saved as shape bool
  mutation extra as shape bool
  action save:
    send saved = writeNote()
  view:
    column:
      text "Edited" testId="dirty"
      button "Save" testId="save" press=save
"#;
    let accepts = |source: &str| {
        let bytes = contract::compile(source).unwrap().encode();
        let binding = b"save\0dirty\0saved\0writeNote";
        unsafe {
            core_product::exact_mac_save_matches(
                bytes.as_ptr(),
                bytes.len(),
                binding.as_ptr(),
                binding.len(),
            )
        }
    };
    assert!(accepts(source));
    let plan = contract::compile(source).unwrap();
    assert!(exact_core_plan::workspace_save(&plan, "save", "save").is_none());

    // A large helper stays a call in the plan. Smaller helpers can be inlined.
    let body: String = (0..16).map(|n| format!("    let x{n} = {n}\n")).collect();
    let shared = source.replace(
        "  action save:",
        &format!("  action prepare:\n{body}  action save:\n    prepare()"),
    );
    assert!(!accepts(&shared), "press called a second action");
    for (old, new) in [
        (
            "  view:",
            "    another()\n  action another:\n    send extra = writeNote()\n  view:",
        ),
        ("dirty", "changed"),
        ("writeNote", "discardDraft"),
        ("saved", "deleted"),
        (" press=save", ""),
        (
            "send saved = writeNote()",
            "send saved = writeNote()\n    send extra = writeNote()",
        ),
        (
            "column:",
            "column:\n      button \"Other\" testId=\"save\" press=save",
        ),
    ] {
        let bad = source.replace(old, new);
        assert!(!accepts(&bad), "{bad}");
    }
}
