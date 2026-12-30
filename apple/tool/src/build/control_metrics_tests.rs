use super::*;

#[test]
fn date_metrics_capture_each_language_that_a_date_can_have() {
    let file = root().join("semantics/corpus/localized/texts.contract");
    let source = "component App:\n  view:\n    column -exact-max-text-size=\"large\" lang=\"zh-Hant-x-long-tag\":\n      text t(\"plain\")\n      input type=\"date\" aria-label=\"Day\"\n";
    let app = contract::compile_path_source(&file, source).unwrap();
    let mut links = String::new();
    button_metrics::content(&app).emit(false, &mut Vec::new(), &mut String::new(), &mut links);
    let mut tags = vec!["", "zh-Hant"];
    tags.extend(app.locales.iter().map(|table| app.str(table.name)));
    tags.sort_unstable();
    assert!(tags.len() > 2);
    let expected = format!("let dateLanguages = {tags:?}\n");
    assert!(links.contains(&expected), "{links}");
    assert!(
        links.contains("let admittedButtonLimits: [UInt32] = [4]"),
        "{links}"
    );
}

#[test]
fn menus_capture_option_titles_in_each_language() {
    let file = root().join("semantics/corpus/localized/texts.contract");
    let source = r#"component App:
  view:
    select aria-label="Choice":
      option t("plain") value="a"
"#;
    let plan = contract::compile_path_source(&file, source).unwrap();
    let mut links = String::new();
    button_metrics::content(&plan).emit(false, &mut Vec::new(), &mut String::new(), &mut links);
    for table in &plan.locales {
        let title = plan.localized(plan.str(table.name), "plain").unwrap();
        assert!(links.contains(title), "missing {title} in {links}");
    }
}

#[test]
fn only_limits_above_measured_controls_get_snapshots() {
    let plan = contract::compile(
        r#"component App:
  view:
    column:
      text "Aside" -exact-max-text-size="small"
      input type="date" aria-label="Day"
      input type="checkbox" aria-label="Done"
      select aria-label="Choice":
        option "Alpha"
"#,
    )
    .unwrap();
    let mut links = String::new();
    button_metrics::content(&plan).emit(false, &mut Vec::new(), &mut String::new(), &mut links);
    assert!(
        links.contains("typealias SessionButtonSnapshot = FormMetrics"),
        "{links}"
    );
}

#[test]
fn date_picker_selects_the_scene_reader_only_in_products_that_present_dates() {
    let dir = tempfile::tempdir().unwrap();
    for (element, day, time, date_time) in [
        ("input type=\"date\" aria-label=\"Due\"", true, false, false),
        ("input type=\"date\" multiple=true aria-label=\"Days\"", false, false, false),
        (
            "column:\n      input type=\"date\" aria-label=\"Day\"\n      input type=\"date\" multiple=true aria-label=\"Days\"",
            true,
            false,
            false,
        ),
        ("input type=\"time\" aria-label=\"Start\"", false, true, false),
        ("input type=\"datetime-local\" aria-label=\"At\"", false, false, true),
        (
            "column:\n      input type=\"date\" aria-label=\"Day\"\n      input type=\"time\" aria-label=\"Start\"",
            true,
            true,
            false,
        ),
        ("input aria-label=\"Title\"", false, false, false),
        (
            "select aria-label=\"Sort\":\n      option \"First\"",
            false,
            false,
            false,
        ),
    ] {
        let button = day || time || date_time;
        let multiple = element.contains("multiple=true");
        let expected = button || multiple;
        let app = contract::compile(&format!("component App:\n  view:\n    {element}\n")).unwrap();
        let mut sources = Vec::new();
        let mut own = Selected::of(&BuildAction::LinkOwn(Own::Core));
        own.select_app_providers(&app, &serde_json::Value::Null, true).unwrap();
        assert_eq!(own.config.uikit.date_metrics, day, "{element}");
        let popup = element.starts_with("select");
        assert_eq!(own.config.uikit.button_metrics, day || popup, "{element}");
        if day {
            let mut links = String::new();
            button_metrics::content(&app).emit(false, &mut sources, &mut String::new(), &mut links);
            assert!(links.contains("typealias SessionButtonSnapshot = DateMetrics"));
            assert!(links.contains("let admittedButtons: [ButtonFace: [String]] = [:]"));
        }
        let hosts = swift_link::select_opt_in_hosts(
            &app,
            dir.path(),
            false,
            false,
            false,
            &mut sources,
            &own,
        )
        .unwrap();
        for (file, linked) in [
            ("DatePicker.swift", day),
            ("DateMetrics.swift", day),
            ("TextSizeCategory.swift", day || popup),
            ("MultipleDates.swift", multiple),
            ("PickerButton.swift", button),
            ("TimePicker.swift", time || date_time),
            ("DateTimePicker.swift", date_time),
            ("PickerValue.swift", expected),
        ] {
            assert_eq!(
                sources.iter().any(|p| p.ends_with(file)),
                linked,
                "{element} {file}"
            );
        }
        own.config.select_controls(&hosts);
        let plan = own.ios_plan(false, ("rust-native", "aarch64-apple-ios", "session"), true);
        // A macOS module pack has no links file.
        for links in [Some("links.rs"), None] {
            let args = core_archive_recipe("out", &plan, links).unwrap().join(" ");
            assert_eq!(args.contains("exact_date_input"), expected, "{element} {links:?}");
            assert_eq!(args.contains("exact_multiple_dates"), multiple);
        }
    }
}

#[test]
fn a_color_well_links_only_with_a_color_input() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, reloadable, expected) in [
        ("color", false, true),
        ("email", false, false),
        ("email", true, true),
    ] {
        let source =
            format!("component App:\n  view:\n    input type=\"{kind}\" aria-label=\"Tint\"\n");
        let app = contract::compile(&source).unwrap();
        let mut sources = Vec::new();
        let mut own = Selected::of(&BuildAction::LinkOwn(Own::Core));
        let hosts = swift_link::select_opt_in_hosts(
            &app,
            dir.path(),
            false,
            reloadable,
            false,
            &mut sources,
            &own,
        )
        .unwrap();
        for file in ["ColorWell.swift", "ColorChoice.swift", "PickerButton.swift"] {
            let linked = sources.iter().any(|p| p.ends_with(file));
            assert_eq!(linked, expected, "{kind} {file}");
        }
        assert_eq!(crate::selection::native(&app, "Field"), kind == "email");
        own.config.color_well = hosts.color_well;
        let plan = own.ios_plan(false, ("rust-native", "aarch64-apple-ios", "session"), true);
        let args = core_archive_recipe("out", &plan, Some("links.rs")).unwrap();
        assert_eq!(
            args.join(" ").contains("exact_color_input"),
            expected,
            "{kind}"
        );
    }
}
