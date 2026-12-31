use super::{fs, reuse, root, strings, Path, SelectedPlan};
use exact_apple_tool::build::scene_headers;

pub(super) fn swift_driver(triple: &str, sdk: &str) -> Vec<String> {
    strings(&["--sdk", "macosx", "swiftc", "-target", triple, "-sdk", sdk])
}

// Product and cached development hosts must agree on the selected scene and bridge.
pub(super) fn write_host_headers(
    work: &Path,
    selected: &SelectedPlan,
    (header, swift): (String, String),
    template: bool,
) -> Result<(), String> {
    let plan = &selected.archive_plan;
    let (c, swift_scene) = if plan.mac_access_sets {
        exact_scene::OptionalHeaders::Collections(
            plan.playback.audio,
            plan.field_decorations,
            selected.scene_admission,
            plan.catalogue.starts_with("rust-vectors"),
            plan.images,
            plan.tier2,
        )
        .headers()
    } else if plan.playback.audio || plan.field_decorations {
        exact_scene::OptionalHeaders::Native(
            plan.playback.audio,
            false,
            plan.field_decorations,
            selected.scene_admission,
            plan.catalogue.starts_with("rust-vectors"),
            plan.images,
            plan.tier2,
        )
        .headers()
    } else {
        scene_headers(
            selected.scene_admission,
            plan.catalogue.starts_with("rust-vectors"),
            // As the engine's own rows are chosen.
            selected.native_hints || selected.uniform,
            selected.typography || selected.archive_plan.images,
            plan.images,
            plan.tier2,
        )
    };
    let write =
        |file: &str, text: &str| fs::write(work.join(file), text).map_err(|e| e.to_string());
    write("Scene.h", c)?;
    write("Scene.swift", swift_scene)?;
    if selected.workspace {
        // Keep the selected reader in the same file as the private table class.
        let mut workspace = include_str!("../swift/Workspace.swift").to_owned();
        exact_apple_tool::swift_sources!(workspace; plan.mac_table => [include_str!("../swift/WorkspaceColumns.swift")]
            else include_str!("../swift/WorkspaceList.swift"));
        if !plan.mac_table {
            exact_apple_tool::swift_sources!(workspace; selected.workspace_counts => [include_str!("../swift/WorkspaceCount.swift")]
                else r#"extension MacDataTable {
  struct Accessory: Equatable {
    mutating func take(_: UInt32, _: String, _: Snapshot) -> Bool { false }
    func detail(_ parts: [String], _ title: String) -> String { MacDataTable.details(parts, title) }
  }
}
"#);
        }
        exact_apple_tool::swift_sources!(workspace; selected.workspace_activation => [include_str!("../swift/WorkspaceActivation.swift")]
            else "extension MacDataTable { func installActivation() {} }\n");
        exact_apple_tool::swift_sources!(workspace; plan.mac_type_select => [include_str!("../swift/WorkspaceTypeSelect.swift")]);
        write("Workspace.swift", &workspace)?;
    }
    if selected.tier2 {
        write("ExglWire.swift", exact_scene::EXGL_SWIFT)?;
    }
    if selected.box_shadow && selected.native_hints {
        write("ShadowWire.swift", exact_scene::SHADOW_SWIFT)?;
    }
    let copy = |dir: &str, file: &str| {
        fs::copy(root().join(dir).join(file), work.join(file))
            .map_err(|e| format!("copy {file}: {e}"))
    };
    if selected.worlds {
        copy("apple/world/include", "exact_world.h")?;
        if selected.surfaces {
            copy("apple/world/include", "exact_world_surface.h")?;
        }
        if plan.development {
            copy("apple/world/include", "exact_world_snapshot.h")?;
        }
    }
    if selected.transport {
        copy("apple/transport", "Carrier.h")?;
    }
    write("Links.h", &header)?;
    write("Links.swift", &swift)?;
    let mut bridge = String::from(if template { "#pragma once\n" } else { "" });
    for (enabled, name) in [
        (plan.mac_type_select, "EXACT_MAC_TYPE_SELECT"),
        (plan.interest, "EXACT_INTEREST"),
        (plan.apple_backdrop, "EXACT_APPLE_BACKDROP"),
        (plan.popover_side, "EXACT_POPOVER_SIDE"),
        (plan.box_transforms, "EXACT_BOX_TRANSFORMS"),
        (plan.list_transitions, "EXACT_LIST_TRANSITIONS"),
        (plan.background_layers, "EXACT_BACKGROUND_LAYERS"),
        (plan.geometry_observers, "EXACT_GEOMETRY_OBSERVERS"),
        (selected.native_hints, "NATIVE_HINTS"),
        (selected.scene_admission, "SCENE_ADMISSION"),
        (plan.images, "IMAGES"),
        (selected.vectors, "VECTORS"),
    ] {
        if enabled {
            bridge.push_str(&format!("#define {name} 1\n"));
        }
    }
    bridge.push_str("#include \"Session.h\"\n#include \"Clock.h\"\n#include \"Links.h\"\n");
    let name = if selected.embedded_session {
        "EmbeddedBridge.h"
    } else {
        "Bridge.h"
    };
    write(name, &bridge)
}

pub(super) fn development_flags() -> Vec<String> {
    strings(&["-Onone", "-D", "DEVELOPMENT"])
}

pub(super) fn swift_job_flags(work: &Path, release: bool, help: &str) -> Vec<String> {
    let mut flags = if release {
        strings(&["-Osize", "-g", "-emit-object"])
    } else {
        development_flags()
    };
    flags.extend(strings(&[
        "-whole-module-optimization",
        "-module-name",
        exact_apple_stamp::plist::APP_MODULE,
    ]));
    // Swift keys the job on the precompiled header path. Give it a stable
    // directory under the build lock, outside the disposable generation.
    flags.extend(reuse::swift_cache_options(work, help));
    flags
}
