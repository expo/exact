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
    for (old, new) in [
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
