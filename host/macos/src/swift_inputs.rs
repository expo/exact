use super::{fs, root, scene_headers, strings, Path, PathBuf, SelectedPlan, HOST_SOURCES};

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

pub(super) fn swift_imports(work: &Path) -> Vec<String> {
    strings(&[
        "-parse-as-library",
        "-swift-version",
        "5",
        "-import-objc-header",
        work.join("Bridge.h").to_str().unwrap(),
        "-I",
        work.to_str().unwrap(),
        "-I",
        root().join("apple/include").to_str().unwrap(),
        "-I",
        root().join("uniform/apple/include").to_str().unwrap(),
    ])
}

pub(super) fn frameworks(s: &SelectedPlan) -> Vec<String> {
    let mut names = vec!["AppKit", "CoreText", "QuartzCore", "Security"];
    names.extend((s.archive_plan.images || s.archive_plan.canvas_capture).then_some("ImageIO"));
    names.extend(s.webview.then_some("WebKit"));
    names.extend((s.audio || s.video || s.worlds).then_some("AVFoundation"));
    names.extend(s.archive_plan.sounds.then_some("AVFAudio"));
    names.extend(s.video_controls.then_some("AVKit"));
    if s.worlds || s.uniform {
        names.extend(["Metal", "MetalPerformanceShaders"]);
    }
    names.extend(s.worlds.then_some("GameController"));
    names.extend(s.uniform.then_some("Accelerate"));
    names
        .into_iter()
        .flat_map(|name| strings(&["-framework", name]))
        .collect()
}

pub(super) fn host_sources(s: &SelectedPlan, work: &Path, calls: bool) -> Vec<PathBuf> {
    let ws = root();
    let dir = ws.join("host/macos/swift");
    let mut sources: Vec<_> = HOST_SOURCES.iter().map(|f| dir.join(f)).collect();
    // Swift can ignore the AppKit version in DragLinks and TabStrip after an unversioned
    // canImport(AppKit) in Scene.swift or a package.
    sources.extend([work.join("Links.swift"), work.join("Scene.swift")]);
    sources.extend(calls.then(|| ws.join("apple/native-views/AppWorker.swift")));
    let chrome = s.has_window_registry();
    let shadow = s.box_shadow && s.native_hints;
    let menus = s.has_menu_host();
    let rules = chrome || menus || s.field || s.field_keys;
    sources.extend(rules.then(|| dir.join("WorkspaceRules.swift")));
    sources.extend(s.workspace.then(|| work.join("Workspace.swift")));
    for (enabled, name) in [
        (s.workspace, "Documents"),
        (s.document, "PackageDocument"),
        (calls, "Calls"),
        (s.scroll, "Scroll"),
        (s.scroll, "ScrollReports"),
        (s.scroll, "ListPlacement"),
        (s.scroll, "ListReader"),
        (s.scroll, "RowRecycle"),
        (s.router, "Router"),
        (s.dialogs, "Dialogs"),
        (menus, "Menus"),
        (menus && !s.menu_shortcuts, "NoMenuShortcuts"),
        (s.form_controls && s.native_hints, "FormControls"),
        (shadow, "BoxShadow"),
        (chrome, "Chrome"),
        (s.toolbar_menus(), "ToolbarMenu"),
        (s.field, "DragDrop"),
        (s.origin && s.account.is_none(), "OriginStartup"),
        (s.video, "VideoView"),
        (s.video_controls, "VideoControls"),
        (s.video_picture, "MacVideoPicture"),
        (s.video_reports, "MacVideoReports"),
        (s.worlds, "WorldView"),
        (s.field, "Field"),
        (s.field && s.recipient_fields, "Recipients"),
        (
            s.field && s.recipient_fields && s.archive_plan.field_length,
            "RecipientLength",
        ),
        (s.tier2, "GlyphText"),
        (s.uniform, "Uniform"),
        (s.uniform, "DrawnTexts"),
        (s.character_ranges, "CharacterRange"),
        (s.definitions, "Definitions"),
        (s.definitions && s.tier2, "GlyphDefinitions"),
        (s.archive_plan.images, "Images"),
        (s.vectors, "Vectors"),
        (s.transport, "TransportHost"),
        (s.clock, "Wake"),
        (s.custom_fonts, "Fonts"),
        (s.archive_plan.development, "ControlServer"),
        (s.archive_plan.development, "ControlTrace"),
    ] {
        if enabled {
            sources.push(dir.join(format!("{name}.swift")));
        }
    }
    if let Some(account) = &s.account {
        account.appkit_sources(&mut sources);
    }
    let live = |selected: bool| s.live_reads && selected;
    for (enabled, path) in [
        (s.native_views, "apple/native-views/NativeViewHost.swift"),
        (s.worker_engine, "apple/worker/CoreTextMeasure.swift"),
        (s.tier2, "apple/selection/GlyphLayout.swift"),
        (s.uniform, "apple/uniform/Pages.swift"),
        (s.tier2, "apple/selection/GlyphInks.swift"),
        (
            s.tier2 && s.character_ranges,
            "apple/selection/GlyphCharacter.swift",
        ),
        (
            s.webview,
            "modules/packages/webview/swift/ExactWebView.swift",
        ),
        (
            s.archive_plan.images
                || s.archive_plan.canvas_capture
                || s.video
                || s.audio
                || s.drag_files
                || s.archive_plan.mac_show_file
                || s.archive_plan.app_upload
                || s.archive_plan.app_download,
            "apple/image-pipeline/ExactAppFiles.swift",
        ),
        (
            s.archive_plan.canvas_capture,
            "apple/surface/swift/CanvasCapture.swift",
        ),
        (s.audio, "apple/video/AudioPlayer.swift"),
        (
            s.archive_plan.playback.audio_level,
            "apple/video/AudioLevel.swift",
        ),
        (s.video, "apple/video/VideoResolution.swift"),
        (s.video_poster, "apple/video/VideoPoster.swift"),
        (
            s.video_poster && s.video_controls,
            "apple/video/VideoPosterControls.swift",
        ),
        (s.video_part, "apple/video/VideoPart.swift"),
        (s.video_picture, "apple/video/VideoPicture.swift"),
        (s.video_reports, "apple/video/VideoReports.swift"),
        (s.worlds, "apple/world/swift/WorldAudio.swift"),
        (s.worlds, "apple/world/swift/WorldGamepads.swift"),
        (s.surfaces, "apple/surface/swift/SurfaceView.swift"),
        (s.surfaces, "apple/surface/swift/MouseInput.swift"),
        (s.surfaces, "apple/surface/swift/MouseReader.swift"),
        (
            s.vectors || s.template_icons,
            "apple/vectors/swift/VectorRecord.swift",
        ),
        (s.vector_dashes, "apple/vectors/swift/VectorDashes.swift"),
        (s.vector_loops, "apple/vectors/swift/VectorLoops.swift"),
        (s.transport, "apple/transport/Carrier.swift"),
        (s.live_reads, "apple/transport/ReplyProtocol.swift"),
        (live(s.transport), "apple/transport/CarrierProtocol.swift"),
        (
            live(s.account.is_some()),
            "apple/account-origin/swift/AccountOriginProtocol.swift",
        ),
        (
            !s.archive_plan.event_streams.is_empty(),
            exact_apple_tool::build::streams::SOURCE,
        ),
        (
            exact_apple_tool::build::streams::sockets(&s.archive_plan.event_streams),
            exact_apple_tool::build::streams::SOCKET_SOURCE,
        ),
        (s.archive_plan.app_socket, "apple/streams/ActorSocket.swift"),
    ] {
        if enabled {
            sources.push(ws.join(path));
        }
    }
    for (enabled, name) in [
        (s.archive_plan.app_http, "HttpSender"),
        (s.archive_plan.app_upload, "HttpUpload"),
        (s.archive_plan.app_download, "HttpDownload"),
    ] {
        sources.extend(enabled.then(|| ws.join(format!("apple/native-views/{name}.swift"))));
    }
    if s.archive_plan.sounds {
        sources.extend(exact_apple_tool::build::sounds::SOURCES.map(|file| ws.join(file)));
    }
    sources.extend(shadow.then(|| work.join("ShadowWire.swift")));
    sources.extend(s.tier2.then(|| work.join("ExglWire.swift")));
    sources
}

#[test]
fn only_a_named_sound_can_supply_playback_levels() {
    use crate::{admit_plan, select::select_for_plan, MacosAppConfig};
    use exact_module_schema::local::media::PACKAGE_ID;
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    fs::write(
        app.join("app.json"),
        serde_json::json!({"app":{"id":"org.exact.note","name":"Note"},"packages":[PACKAGE_ID]})
            .to_string(),
    )
    .unwrap();
    let entry = app.join("app.contract");
    let check = |plan: &exact_plan::Plan, reads: bool| {
        let selected = select_for_plan(plan, &MacosAppConfig::defaults_for("Note"), true);
        let sources = host_sources(&selected, app, false);
        assert_eq!(
            sources.iter().any(|p| p.ends_with("AudioLevel.swift")),
            reads
        );
        assert_eq!(
            selected
                .archive_plan
                .product_rustflags()
                .contains(&"exact_audio_level"),
            reads
        );
    };
    check(
        &contract::compile("component App:\n  view:\n    audio \"assets/note.wav\" id=\"note\"\n")
            .unwrap(),
        false,
    );
    for id in ["note", "missing"] {
        fs::write(
            &entry,
            format!(
                r#"use playbackLevel from "{PACKAGE_ID}"
component App:
  resource peak = playbackLevel(id="{id}") as shape number
  view:
    column:
      audio "assets/note.wav" id="note"
      text `${{peak}}`
"#
            ),
        )
        .unwrap();
        let contract::PortCompiled::Ordinary(plan, _) =
            contract::compile_path_ported_for_target(&entry, "macos").unwrap()
        else {
            panic!("expected a standalone app")
        };
        let admission = admit_plan(&plan, app, false);
        if id == "missing" {
            assert!(admission
                .unwrap_err()
                .iter()
                .any(|r| r.message.contains("playbackLevel needs a sound")));
            continue;
        }
        admission.unwrap();
        check(&plan, true);
        let refusals = admit_plan(&plan, app, true).unwrap_err();
        assert!(
            refusals.iter().any(|r| r
                .message
                .contains("Build a standalone Mac app to read playbackLevel.")),
            "{refusals:?}"
        );
        let config = MacosAppConfig::defaults_for("Note");
        let shared = super::select::dynamic_dev_selection(&config.minimum_os);
        assert!(!host_sources(&shared, app, false)
            .iter()
            .any(|p| p.ends_with("AudioLevel.swift")));
        #[cfg(target_os = "macos")]
        super::tests::typecheck_sources(
            &config,
            select_for_plan(&plan, &config, true),
            Some(super::local::macos(&plan, app).unwrap()),
        );
    }
}

#[test]
fn only_a_poster_links_the_video_image_and_its_overlay() {
    use crate::{build::emit_links, select::select_for_plan, MacosAppConfig};

    let config = MacosAppConfig::defaults_for("Film");
    for (props, poster, overlay) in [
        ("controls=true", false, false),
        ("poster=\"assets/cover.png\"", true, false),
        ("poster=\"assets/cover.png\" controls=true", true, true),
    ] {
        let plan = contract::compile(&format!(
            "component App:\n  view:\n    video src=\"assets/clip.mp4\" {props} width=160 height=90\n"
        )).unwrap();
        for release in [false, true] {
            let selected = select_for_plan(&plan, &config, release);
            let sources = host_sources(&selected, Path::new("."), false);
            let has = |file: &str| sources.iter().any(|p| p.ends_with(file));
            assert_eq!(has("VideoPoster.swift"), poster);
            assert_eq!(has("VideoPosterControls.swift"), overlay);
            assert_eq!(emit_links(&selected).1.contains("vid.showPoster("), poster);
        }
    }
}
