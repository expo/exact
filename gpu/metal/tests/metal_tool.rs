//! What the build script says when a Metal tool does not start.
#[path = "../metal_tool.rs"]
mod metal_tool;

/// A toolchain directory that is gone, as after its disk image is unmounted, is
/// refused by the path that was tried and the variable that named it.
#[test]
fn a_tool_missing_from_the_named_toolchain_is_refused_by_path_and_variable() {
    let refusal = |tool: &str| {
        metal_tool::run("macosx", &[tool, "-c", "a.metal"], |key| match key {
            "EXACT_METAL_TOOLCHAIN" => Some("/nonexistent/toolchain".into()),
            "EXACT_METAL_SDK_MACOSX" => Some("/sdk".into()),
            _ => None,
        })
        .unwrap_err()
    };
    for tool in ["metal", "metallib"] {
        let refusal = refusal(tool);
        for part in [
            format!("\"/nonexistent/toolchain/{tool}\" from EXACT_METAL_TOOLCHAIN"),
            format!("`\"$EXACT_METAL_TOOLCHAIN/{tool}\" --version`"),
        ] {
            assert!(refusal.contains(&part), "{part} is not in: {refusal}");
        }
    }
}
