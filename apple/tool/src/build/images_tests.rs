use super::*;
#[test]
fn seeded_image_api_hooks_refuse_missing_and_duplicate_declarations() {
    let source = include_str!("../../../include/Session.h");
    image_api_from(source, true).unwrap();
    let anchor = "void *exact_snapshot_create(void);";
    assert_eq!(source.matches(anchor).count(), 1);
    for seed in [
        source.replace(anchor, ""),
        source.replace(anchor, &anchor.repeat(2)),
    ] {
        assert!(image_api_from(&seed, true)
            .unwrap_err()
            .to_string()
            .contains("restore exactly one"));
    }
}

#[test]
fn image_snapshot_exports_follow_scene_admission() {
    for admission in [false, true] {
        let (header, swift) = image_api(admission).unwrap();
        for suffix in ["visit_titles", "title", "apply_measured"] {
            let name = format!("exact_images_snapshot_{suffix}");
            assert_eq!(header.contains(&name), admission);
            assert_eq!(swift.contains(&name), admission);
        }
        assert!(header.contains("exact_images_snapshot_visit_reorders"));
    }
}

#[test]
fn image_results_link_only_the_selected_callbacks() {
    for (binding, load, error) in [
        ("", false, false),
        ("load=done", true, false),
        ("error=failed", false, true),
        ("load=done error=failed", true, true),
    ] {
        let source = format!(
            r#"component App:
  state status = ""
  action done:
    status = "loaded"
  action failed(message: string):
    status = message
  view:
    column:
      image "symbol:star" {binding}
      text status
"#
        );
        let plan = contract::compile(&source).unwrap();
        let hooks = ImageEvents::select(&plan, true, false);
        let mut out = String::new();
        hooks.emit(&mut out);
        assert_eq!(out.contains("func notifyImageLoadedHook("), load);
        assert_eq!(out.contains("func notifyImageFailedHook("), error);
        assert_eq!(out.contains("ImageLoadHost"), load || error);
        assert!(!ImageEvents::select(&plan, false, true).any());
        assert!(ImageEvents::select(&plan, true, true).error);
        if error {
            assert!(
                CapturedInputs::for_plan(&plan, false, false, false, false)
                    .unwrap()
                    .shown
            );
        }
    }
}

#[test]
fn image_data_decoder_follows_the_image_source() {
    use crate::build::swift_hooks::SwiftHooks;
    for (expression, selected) in [
        (r#""assets/card.png""#, false),
        (r#""https://cdn.example/photo""#, false),
        (r#""symbol:star""#, false),
        (r#""data:image/png,raw""#, false),
        (r#""data:image/svg+xml;base64,AA==""#, false),
        (r#""data:image/png;base64,AA==""#, true),
        (r#"" DATA:IMAGE/GIF;BASE64,AA== ""#, true),
        (r#"`https://cdn.example/${body}`"#, false),
        (r#"`data:image/webp;base64,${body}`"#, true),
        (
            r#"body == "" ? "assets/photo.jpg" : "data:image/jpeg;base64,AA==""#,
            true,
        ),
    ] {
        let source = format!(
            r#"component App:
  state body = ""
  view:
    column:
      text body
      image ({expression})
"#
        );
        let plan = contract::compile(&source).unwrap();
        let mut links = String::new();
        SwiftHooks {
            images: true,
            image_data: uses_image_data(&plan),
            ..Default::default()
        }
        .emit(&mut links);
        assert_eq!(
            links.contains("Data(base64Encoded:"),
            selected,
            "{expression}"
        );
    }
}

#[test]
fn remote_tab_icons_follow_the_plan_and_reloadable_hosts() {
    use crate::build::swift_link::select_opt_in_hosts;
    let local = include_str!("../../tests/test_identifiers/app.contract");
    let remote = local.replace("symbol:layers", "https://example.org/profile.png");
    let root = root().join("apps/hello");
    let select = |source, canvas, resident, origin| {
        let plan = contract::compile(source).unwrap();
        let mut own = core_product::Selected::of(&BuildAction::Link);
        own.configure_plan_providers(&plan, &serde_json::json!({}), (canvas, resident, origin))
            .unwrap();
        let mut files = Vec::new();
        let hosts =
            select_opt_in_hosts(&plan, &root, canvas, resident, false, &mut files, &own).unwrap();
        if !resident {
            assert_eq!(own.remote_tab_icons, hosts.remote_tab_icons);
        }
        (hosts.native_tab_bar, hosts.remote_tab_icons)
    };
    assert_eq!(select(local, false, false, false), (true, false));
    let mixed = local.replace("tablist", "Tablist");
    assert_eq!(select(&mixed, false, false, false), (false, false));
    assert_eq!(select(&remote, false, false, false), (true, true));
    assert_eq!(select(local, false, true, false), (true, true));
    assert_eq!(select(&remote, true, false, false), (false, false));
    assert_eq!(select(&remote, false, false, true), (false, false));
    assert_eq!(select(local, false, false, true), (true, false));
}
