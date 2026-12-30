use std::fmt::Write;

pub(crate) fn emit_materials(swift: &mut String) {
    swift.push_str(include_str!("../swift/Materials.swift"));
    swift.push_str("\nprivate func macBackdrop(_ row: ExactSceneMaterial) -> MacMaterial? {\n  switch row.material {\n");
    for (index, name) in exact_schema::MATERIALS.iter().enumerate() {
        let native = exact_schema::material(name)
            .unwrap()
            .macos
            .trim_start_matches('~');
        let material = match native {
            "glass" | "glassClear" => format!(
                ".glass(clear: {}, prominent: false)",
                native == "glassClear"
            ),
            _ => format!(".blur(.{native})"),
        };
        writeln!(swift, "  case {}: return {material}", index + 1).unwrap();
    }
    swift.push_str("  default: return nil\n  }\n}\n\nprivate func macButtonBackdrop(_ row: ExactSceneButtonFace) -> MacMaterial? {\n  switch row.style {\n");
    for (index, name) in exact_schema::BUTTON_STYLES.iter().enumerate() {
        let style = exact_schema::button_style(name).unwrap();
        if let Some(glass) = style.macos.trim_start_matches('~').strip_prefix("glass") {
            writeln!(
                swift,
                "  case {}: return .glass(clear: {}, prominent: {})",
                index + 1,
                name.contains("clear"),
                glass == "-accent"
            )
            .unwrap();
        }
    }
    swift.push_str("  default: return nil\n  }\n}\n");
}
