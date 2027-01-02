use super::*;

#[test]
fn each_preference_selects_an_appkit_sample_with_only_its_own_reader() {
    for (field, ty, reads, display) in [
        ("prefersColorScheme", "string", true, 0),
        ("orientationType", "string", true, 0),
        ("orientationAngle", "number", true, 0),
        ("liquidGlassAvailable", "bool", true, 0),
        ("screenReader", "string", true, 0),
        ("displayMode", "string", true, 0),
        ("fullscreen", "bool", true, 0),
        ("prefersReducedMotion", "bool", true, 1),
        ("prefersReducedTransparency", "bool", true, 1 << 1),
        ("prefersContrast", "string", true, 1 << 2),
        ("differentiateWithoutColor", "bool", true, 1 << 19),
        ("showBorders", "bool", true, 1 << 20),
        ("width", "number", false, 0),
    ] {
        let plan = contract::compile(&format!(
            r#"type Sample = {{ {field}: {ty} }}
component App:
  resource vp = exactViewport() as shape Sample
  state rows = range(80)
  view:
    column:
      text `${{vp.{field}}}`
      list virtualized=true width=240 height=200 estimated-item-height=40:
        for i in rows key=`r${{i}}`:
          row height=40:
            text `Message ${{i}}`
"#
        ))
        .unwrap();
        for worker in [false, true] {
            let mut config = MacosAppConfig::defaults_for("Scheme");
            config.worker_engine = worker;
            let selected = select_for_plan(&plan, &config, true);
            assert_eq!(selected.worker_engine, worker);
            assert_eq!(selected.viewport, reads, "{field}");
            let (header, swift) = emit_links(&selected);
            let prefix = if worker {
                "exact_worker_"
            } else {
                "exact_clock_shown_"
            };
            let entry = format!("{prefix}resize_with_window_insets_and_preferences");
            assert_eq!(header.contains(&entry), reads);
            assert_eq!(swift.contains(&entry), reads);
            assert_eq!(
                swift.contains("CGDisplayRotation"),
                field.starts_with("orientation")
            );
            if reads {
                assert!(
                    swift.contains("private let readsScreen = false\n"),
                    "{field}"
                );
                let turns = field.starts_with("orientation");
                assert!(swift.contains(&format!("private let readsOrientation = {turns}\n")));
                let reader = field == "screenReader";
                assert!(swift.contains(&format!("private let readsScreenReader = {reader}\n")));
                let screen = matches!(field, "displayMode" | "fullscreen");
                assert!(swift.contains(&format!("private let readsFullscreen = {screen}\n")));
            }
            let scheme = field == "prefersColorScheme";
            let constant = format!("private let readsColorScheme = {scheme}\n");
            assert_eq!(swift.contains(&constant), reads, "{field}");
            let constant = format!("private let readsDisplay: UInt32 = {display}\n");
            assert_eq!(swift.contains(&constant), display != 0, "{field}");
            for (linked, expected) in [
                (
                    "func withGlassAvailability(_ bits: UInt32)",
                    field == "liquidGlassAvailable",
                ),
                ("#selector(displayChanged)", display != 0),
                ("import Accessibility\n", field == "showBorders"),
            ] {
                assert_eq!(swift.contains(linked), expected, "{field}: {linked}");
            }
        }
    }
}

#[test]
fn plain_window_edges_link_the_scheme_observer_only_for_a_scheme_read() {
    let mut config = MacosAppConfig::defaults_for("Window");
    config.worker_engine = false;
    for field in ["pointer", "prefersColorScheme"] {
        let plan = contract::compile(&format!(
            r#"type Sample = {{ {field}: string }}
component App:
  resource vp = exactViewport() as shape Sample
  view:
    text vp.{field} height="var(--exact-window-content-safe-area-inset-top, 1px)"
"#
        ))
        .unwrap();
        let selected = select_for_plan(&plan, &config, true);
        assert!(selected.window_content_insets && selected.captured.is_none());
        let (header, swift) = emit_links(&selected);
        let reads = field == "prefersColorScheme";
        let entry = if reads {
            "exact_session_resize_with_window_insets_and_preferences"
        } else {
            "exact_session_resize_with_window_insets"
        };
        assert!(header.contains(&format!("int32_t {entry}(")));
        assert!(swift.contains(&format!("private let reportWindowInsets = {entry}\n")));
        assert_eq!(swift.contains("NSApp.observe("), reads);
        assert_eq!(swift.contains("var dark: Bool?"), reads);
    }
}

#[test]
fn shared_windows_defer_both_open_paths_for_the_first_scheme() {
    let mut config = MacosAppConfig::defaults_for("Windows");
    for (field, ty, reads) in [
        ("prefersColorScheme", "string", true),
        ("liquidGlassAvailable", "bool", true),
        ("screenReader", "string", true),
        ("displayMode", "string", true),
        ("fullscreen", "bool", true),
        ("prefersReducedMotion", "bool", true),
        ("prefersContrast", "string", true),
        ("showBorders", "bool", true),
        ("safeAreaTop", "number", true),
        ("safeAreaRight", "number", true),
        ("safeAreaBottom", "number", true),
        ("safeAreaLeft", "number", true),
        ("width", "number", false),
    ] {
        let plan = contract::compile(&format!(
            r#"type Sample = {{ {field}: {ty} }}
routes nav:
  home "/"
  note "/note" window=reuse
component App:
  resource vp = exactViewport() as shape Sample
  view:
    column:
      text `${{vp.{field}}}`
      list virtualized=true height=200:
        for i in range(80) key=i:
          text i
"#
        ))
        .unwrap();
        for worker in [false, true] {
            config.worker_engine = worker;
            let selected = select_for_plan(&plan, &config, true);
            assert!(selected.multi_window && selected.captured.is_some());
            assert_eq!(selected.worker_engine, worker);
            let (_, swift) = emit_links(&selected);
            let eager = !worker && !reads;
            assert!(
                swift.contains(&format!("let macWindowOpensAtCreation = {eager}")),
                "{field}, worker {worker}"
            );
            if !worker {
                assert!(swift.contains("macWindowOpensAtCreation ? Array(url.utf8) : []"));
                assert!(swift.contains("appLinks(macWindowOpensAtCreation)"));
            }
        }
    }
    let session = include_str!("../../swift/SessionView.swift");
    assert!(session.contains("if appHandle == nil || !macWindowOpensAtCreation {"));
}

#[test]
fn only_concentric_corners_link_the_window_probe() {
    for (radius, follows) in [("9px", false), ("max(4px, -exact-concentric)", true)] {
        let plan = contract::compile(&format!(
            r#"component App:
  state rows = range(80)
  view:
    column:
      list virtualized=true width=240 height=200 estimated-item-height=40:
        for i in rows key=i:
          row height=40:
            text "Message"
      view height=80 border-radius="{radius}"
"#
        ))
        .unwrap();
        for worker in [false, true] {
            let mut config = MacosAppConfig::defaults_for("Corners");
            config.worker_engine = worker;
            let selected = select_for_plan(&plan, &config, true);
            assert_eq!(selected.worker_engine, worker);
            let (header, swift) = emit_links(&selected);
            assert_eq!(swift.contains("class WindowCorners"), follows);
            assert_eq!(
                header.contains("exact_worker_window_corners("),
                worker && follows
            );
        }
    }
}

#[test]
fn page_glass_links_without_a_display_observer() {
    for field in ["liquidGlass", "hasFocus"] {
        let plan = contract::compile(&format!(
            "type Page = {{ {field}: bool }}\ncomponent App:\n  resource page = exactPage() as shape Page\n  view:\n    text `${{page.{field}}}`\n"
        )).unwrap();
        let selected = select_for_plan(&plan, &MacosAppConfig::defaults_for("Glass"), true);
        let (_, swift) = emit_links(&selected);
        assert_eq!(
            swift.contains("UIDesignRequiresCompatibility"),
            field == "liquidGlass"
        );
        assert_eq!(
            selected
                .archive_plan
                .product_rustflags()
                .contains(&"exact_page_glass"),
            field == "liquidGlass"
        );
        assert!(!selected.viewport);
    }
}
