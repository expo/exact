use super::emit_session_hooks;
use crate::build::swift_hooks::SwiftHooks;

#[test]
fn scene_state_without_routes_links_only_the_record() {
    for (marker, account_view, selected) in [
        (" restore", false, true),
        ("", false, false),
        (" restore", true, true),
        ("", true, false),
    ] {
        let plan = contract::compile(&format!(
            "component App:\n  state selection = \"\"{marker}\n  view:\n    text selection\n"
        ))
        .unwrap();
        let mut hooks = SwiftHooks {
            account_view,
            ..Default::default()
        };
        hooks.configure_window_hosts(&plan, false, false, false, false, false);
        if account_view {
            hooks.configure_window_hosts(&plan, true, false, false, false, false);
            let mut header = String::new();
            let mut aliases = String::new();
            crate::build::origin::HostCalls::of(false, false, false, hooks.state_only_scene).bind(
                "exact_account_view_",
                &mut header,
                &mut aliases,
            );
            for call in ["waiting_for_login", "export_nav", "restore_nav"] {
                let name = format!("exact_account_view_{call}");
                assert_eq!(header.contains(&name), selected);
                assert_eq!(aliases.contains(&name), selected);
            }
            let mut sources = Vec::new();
            hooks.attach_window_sources(&mut sources);
            assert_eq!(
                sources.iter().any(|p| p.ends_with("OriginRecord.swift")),
                selected
            );
            hooks.configure_window_hosts(&plan, false, false, false, false, false);
        }
        let mut sources = Vec::new();
        hooks.attach_window_sources(&mut sources);
        let mut code = String::new();
        emit_session_hooks(&mut code, &hooks);
        assert_eq!(
            sources
                .iter()
                .any(|path| path.ends_with("SceneRecord.swift")),
            selected
        );
        assert_eq!(code.contains("SceneRecord.export"), selected);
        assert_eq!(code.contains("SceneRecord.restore"), selected);
        let mut header = String::new();
        let mut aliases = String::new();
        crate::build::CapturedInputs::CLOCK_SHOWN.emit_for_host(
            &mut header,
            &mut aliases,
            Default::default(),
            false,
            hooks.state_only_scene,
        );
        for name in ["export_nav", "restore_nav"] {
            assert_eq!(header.contains(name), selected);
            assert_eq!(aliases.contains(name), selected);
        }
        assert!(!aliases.contains("take_window_intent"));
        assert!(!sources
            .iter()
            .any(|path| path.ends_with("Navigation.swift")));
    }
}

#[test]
fn a_local_collection_links_window_records_only_for_marked_state() {
    use crate::build::{catalogue, origin, origin_product};
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app.contract");
    let fixture = crate::build::root().join("apps/notes/fixtures/local");
    std::fs::copy(fixture.join("app.json"), dir.path().join("app.json")).unwrap();
    let source = std::fs::read_to_string(fixture.join("app.contract")).unwrap();
    for marker in ["", " restore"] {
        let selected = !marker.is_empty();
        let opened = r#"state opened = """#;
        std::fs::write(&app, source.replace(opened, &format!("{opened}{marker}"))).unwrap();
        let compiled = contract::compile_path_collection_mapped(&app).unwrap();
        let plan = compiled.plan.plan();
        assert_eq!(plan.has_restoration_state(), selected);
        let archive = crate::selection::OriginArchive::for_envelope(&compiled.envelope).unwrap();
        let mut hooks = SwiftHooks {
            local_collection: true,
            ..Default::default()
        };
        hooks.configure_window_hosts(plan, false, false, true, false, false);
        let (_, args) = origin_product::command(
            dir.path(),
            (catalogue::target(true), false),
            ("rust-native", "shown"),
            (false, archive, &hooks),
        )
        .unwrap();
        assert_eq!(
            args.iter().any(|a| a.contains("exact_restoration_state")),
            selected
        );
        let mut sources = Vec::new();
        hooks.attach_window_sources(&mut sources);
        for source in ["SceneRecord.swift", "OriginRecord.swift"] {
            assert_eq!(sources.iter().any(|file| file.ends_with(source)), selected);
        }
        let mut header = String::new();
        let mut aliases = String::new();
        origin::HostCalls::of(false, false, false, hooks.state_only_scene).bind(
            "exact_origin_view_",
            &mut header,
            &mut aliases,
        );
        for call in ["export_nav", "restore_nav"] {
            let name = format!("exact_origin_view_{call}");
            assert_eq!(header.contains(&name), selected);
            assert_eq!(aliases.contains(&name), selected);
        }
        let mut code = String::new();
        emit_session_hooks(&mut code, &hooks);
        assert_eq!(code.contains("SceneRecord.export"), selected);
        assert_eq!(code.contains("SceneRecord.restore"), selected);
    }
}
