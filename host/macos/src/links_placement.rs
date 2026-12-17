use crate::build::SelectedPlan;

/// The prefix of the session entries that answer a windowed list's placement requests,
/// when this product links the scene consumer (LLP 1172.002.001). Only a standalone
/// product with a captured session and a windowed list links it.
pub(crate) fn list_placement_prefix(selected: &SelectedPlan) -> Option<&'static str> {
    let captured = selected
        .captured
        .filter(|_| selected.scroll && selected.virtual_lists && !selected.origin)?;
    Some(if selected.worker_engine {
        "exact_worker_"
    } else {
        captured.prefix()
    })
}

/// A list's row count and end tolerance for the native inset rules, and the entries that
/// enable placement and answer its requests. Without the consumer core publishes none.
pub(super) fn emit_list_placement(
    selected: &SelectedPlan,
    header: &mut String,
    swift: &mut String,
) {
    let Some(prefix) = list_placement_prefix(selected) else {
        if selected.scroll {
            swift.push_str(
                r#"@inline(__always) func appListRows(_ session: UnsafeMutableRawPointer, _ node: UInt32, _ endSlack: UnsafeMutablePointer<Double>?) -> Int { 0 }
@inline(__always) func appListPlaced(_ session: UnsafeMutableRawPointer, _ sessId: UInt64, _ pubGen: UInt32, _ target: UnsafePointer<ExactSceneTarget>, _ sequence: UInt32, _ epoch: UInt32, _ run: UInt32, _ applied: Double, _ offset: Double, _ cancelled: Bool) -> Bool { true }
"#,
            );
        }
        swift.push_str(
            "@inline(__always) func enableAppListPlacement(_ host: SessionView, _ session: UnsafeMutableRawPointer) {}\n",
        );
        return;
    };
    let enabled = if selected.worker_engine {
        "bool"
    } else {
        "void"
    };
    header.push_str(&format!(
        "size_t {prefix}list_rows(void *, uint32_t, double *);\n\
         bool {prefix}placed(void *, uint64_t, uint32_t, const ExactSceneTarget *, uint32_t, uint32_t, uint32_t, double, double, bool);\n\
         {enabled} {prefix}place_lists(void *, double);\n"
    ));
    swift.push_str(&format!(
        r#"let appListRows = {prefix}list_rows
let appListPlaced = {prefix}placed
/// Core publishes placement requests once the host answers them, at this display's pixel.
@MainActor func enableAppListPlacement(_ host: SessionView, _ session: UnsafeMutableRawPointer) {{
  let scale = host.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 0
  _ = {prefix}place_lists(session, scale > 0 ? 1 / Double(scale) : 0)
}}
"#
    ));
}
