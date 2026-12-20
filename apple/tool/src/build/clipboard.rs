use super::*;

pub use exact_apple_stamp::clipboard_writer;

pub(crate) fn select(
    plan: &exact_plan::Plan,
    manifest: &serde_json::Value,
    standalone: bool,
) -> std::result::Result<bool, String> {
    let selected = exact_apple_stamp::clipboard_writer(plan, manifest)?;
    if selected && !standalone && plan.account_call().is_none() {
        return Err(
            "copyText requires a standalone UIKit product with the clipboard writer linked".into(),
        );
    }
    Ok(selected)
}

pub(super) fn link(
    prefix: &str,
    header: &mut String,
    registry: &mut String,
    sources: &mut Vec<PathBuf>,
) {
    register(prefix, header, registry);
    sources.push(root().join("apple/clipboard/ClipboardCommands.swift"));
}

pub fn register(prefix: &str, header: &mut String, registry: &mut String) {
    *header += &format!(
        "void {prefix}take_clipboard(void *, void *, void (*)(void *, const uint8_t *, size_t));\n"
    );
    *registry += &format!("let takeClipboardWrites = {prefix}take_clipboard\n");
}
