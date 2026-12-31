/// The collection host and its simulator check use the same window entries.
pub(super) fn bind(prefix: &str, header: &mut String, registry: &mut String) {
    if prefix == "exact_account_view_" {
        header.push_str("bool exact_account_view_waiting_for_login(void *);\n");
        registry.push_str("func waitingForLogin(_ raw: UnsafeMutableRawPointer) -> Bool { exact_account_view_waiting_for_login(raw) }\n");
    }
    header.push_str(&format!("const uint8_t *{prefix}export_nav(void *, size_t *);\nbool {prefix}restore_nav(void *, const uint8_t *, size_t);\n"));
    registry.push_str(&format!("let exact_session_export_nav = {prefix}export_nav\nlet exact_session_restore_nav = {prefix}restore_nav\n"));
}
