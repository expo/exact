use super::*;

#[test]
fn plain_text_areas_link_line_layout_even_with_the_system_font() {
    let dir = tempfile::tempdir().unwrap();
    // No text can use a bundled font that the plan does not name.
    let fonts = dir.path().join("assets/fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    std::fs::write(fonts.join("Unnamed.ttf"), "").unwrap();
    let area = r#"textarea aria-label="Note" field-sizing="content" font-family="Poppins""#;
    let reader = r#"text "Title" font-family="Poppins" user-select="text""#;
    let both = format!("column:\n      {area}\n      {reader}");
    let generic = r#"text "Title" font-family="ui-serif""#;
    let generic_reader = format!(r#"{generic} user-select="text""#);
    let generic_area = area.replace("Poppins", "ui-serif");
    let named_label = r#"text "Title" font-family="Georgia, serif""#;
    for (view, named, editor, selection) in [
        (area, true, true, false),
        (reader, true, false, true),
        (both.as_str(), true, true, true),
        (named_label, true, false, false),
        (generic, false, false, false),
        (generic_reader.as_str(), false, false, false),
        (generic_area.as_str(), false, true, false),
        (r#"textarea aria-label="Note""#, false, true, false),
        (r#"text "Title" font-style="italic""#, false, false, false),
    ] {
        let source = format!("component App:\n  view:\n    {view}\n");
        let app = contract::compile(&source).unwrap();
        for reload in [false, true] {
            let mut sources = Vec::new();
            let mut hooks = swift_link::select_opt_in_hosts(
                &app,
                dir.path(),
                false,
                reload,
                false,
                &mut sources,
                &Selected::of(&BuildAction::Link),
            )
            .unwrap();
            hooks.growing_textarea = reload || crate::selection::editor_lines(&app);
            hooks.select_editors(false, false, &mut sources);
            for (file, expected) in [
                ("fonts/FontsHost.swift", true),
                ("fonts/NormalBox.swift", named || editor),
                ("fonts/NormalLine.swift", named),
                ("fonts/EditorLines.swift", editor),
                ("fonts/ReaderLayout.swift", selection),
                ("fonts/LayoutLines.swift", editor || selection),
            ] {
                let linked = sources.iter().any(|path| path.ends_with(file));
                assert_eq!(linked, reload || expected, "{view} {file}");
            }
            (hooks.worker_engine, hooks.typography) = (true, true);
            let mut swift = String::new();
            hooks.emit(&mut swift);
            let worker = swift.contains("func workerNormalLine");
            assert_eq!(worker, reload || named, "{view}");
        }
    }
}

#[test]
fn only_a_fixed_literal_uses_the_text_session() {
    use exact_plan::input::TEXT_ROOT_TABLES;
    use exact_plan::{table_id, Plan, PlanError};
    let literal = contract::compile("component App:\n  view:\n    text \"Other text\"\n").unwrap();
    assert!(Plan::decode_admitted::<TEXT_ROOT_TABLES>(&literal.encode()).is_ok());
    let mut extra = literal.clone();
    extra.add_hatch("badge", Plan::hatch_platform_bit("web"));
    assert!(matches!(
        Plan::decode_admitted::<TEXT_ROOT_TABLES>(&extra.encode()),
        Err(PlanError::UnadmittedTable {
            id: table_id::HATCHES,
            ..
        })
    ));
    let boxes = contract::compile("component App:\n  view:\n    box:\n      text \"Other text\"\n")
        .unwrap();
    for (plan, development, updates, expected) in [
        (&literal, false, false, "session"),
        (&extra, false, false, "transport"),
        (&literal, true, false, "transport"),
        (&literal, false, true, "transport"),
        (&boxes, false, false, "transport"),
    ] {
        let mut selected = Selected::for_build(&BuildAction::Link, development);
        selected.config.uikit.delivery_check = updates;
        let piece = selected.base_session(plan);
        let (_, registry) = register(
            &mut selected,
            plan,
            false,
            false,
            false,
            ("header", "registry"),
        );
        let archive = selected
            .archive(
                Path::new("/out"),
                Options {
                    development,
                    ..Options::release(false)
                },
                Path::new("/catalogue"),
                ("rust", "aarch64-apple-ios", piece),
                false,
            )
            .unwrap();
        assert!(archive.ends_with(format!("libexact_apple_{expected}.a")));
        assert_eq!(registry.contains(OPENS), expected == "session");
        assert_eq!(registry.contains("fixedTextRoot"), expected == "session");
        assert_eq!(
            registry.contains("FixedTextPublication"),
            expected == "session"
        );
    }
}

#[test]
fn a_store_build_of_a_fixed_text_compiles_the_text_session() {
    let literal = "component App:\n  view:\n    text \"Other text\"\n";
    let boxes = "component App:\n  view:\n    box:\n      text \"Other text\"\n";
    // Every feature beside the text needs links that the text session does not hold.
    let selections: [(&str, &str, fn(&mut Selected)); 8] = [
        ("text", literal, |_| {}),
        ("box", boxes, |_| {}),
        ("updates", literal, |s| s.config.uikit.delivery_check = true),
        ("world", literal, |s| s.set_worlds(true)),
        ("watch", literal, |s| s.config.uikit.watch_state = true),
        ("widget", literal, |s| s.config.uikit.widget_values = true),
        ("background", literal, |s| s.background_tasks = true),
        ("observed", literal, |s| s.observed = true),
    ];
    for (name, source, select) in selections {
        let fixed = name == "text";
        let plan = contract::compile(source).unwrap();
        let action = BuildAction::LinkPath {
            core: true,
            out: None,
        };
        let mut selected = Selected::for_build(&action, false);
        select(&mut selected);
        assert_eq!(selected.base_session(&plan), "session");
        let (_, registry) = register(&mut selected, &plan, false, false, false, ("", ""));
        let out = tempfile::tempdir().unwrap();
        let options = Options::release(false);
        let (_, args) = command(out.path(), options, ("rust", "session"), &selected).unwrap();
        let has = |word: &str| args.iter().any(|arg| arg.contains(word));
        assert!(
            !has("exact_watch_state") || (has("exact_root_settings") && !has("exact_core_no_std")),
            "{name}"
        );
        assert_eq!(has("exact_text_root"), fixed, "{name}");
        assert_eq!(has("EXACT_CORE_LINKS"), !fixed, "{name}");
        assert!(has("exact_core_product"), "{name}");
        assert_eq!(registry.contains("fixedTextRoot"), fixed, "{name}");
        assert!(!fixed || selected.delivery.is_none(), "{name}");
    }
}

#[test]
fn the_subtitle_reader_and_layout_link_together_in_each_ios_archive() {
    let flag = "exact_button_subtitles";
    for (direction, stacks) in [("row", false), ("column", true)] {
        let app = contract::compile(&format!(
            "component App:\n  view:\n    button flex-direction=\"{direction}\":\n      text \"Good\"\n      text \"10 minutes\"\n"
        ))
        .unwrap();
        let mut own = Selected::of(&BuildAction::LinkOwn(Own::Core));
        own.config.button_subtitles = exact_core_plan::button_subtitles(&app);
        let plan = own.ios_plan(false, ("rust-native", "aarch64-apple-ios", "session"), true);
        let args = core_archive_recipe("out", &plan, Some("links.rs")).unwrap();
        let session = SessionArchive::for_plan(&app, false, None).unwrap_or_default();
        let (_, _, ordinary) = session.recipe("out", "aarch64-apple-ios", "rust-native", "session");
        let mut sources = Vec::new();
        button_metrics::link_faces(&app, false, &mut sources);
        assert_eq!(
            sources
                .iter()
                .any(|s| s.ends_with("glass/ButtonSubtitle.swift")),
            stacks
        );
        assert_eq!(args.iter().any(|a| a.contains(flag)), stacks);
        assert_eq!(ordinary.iter().any(|a| a.contains(flag)), stacks, "session");
    }
    let resident = prebuilt::Recipe::new(ResidentKind::Core);
    assert!(resident.rust_flags(true, None).contains(flag));
}
