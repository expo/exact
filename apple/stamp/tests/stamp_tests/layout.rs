use super::*;

#[test]
fn loaded_scroll_policies_require_a_capable_template() {
    let app = TempDir::new().unwrap();
    write_hello_app(
        app.path(),
        serde_json::json!({"app":{"id":"com.example.ports","name":"Ports"}}),
    );
    let scroll = "scroll_policy";
    let margins = "view_margins";
    let bars = "system_bars";
    for sdk in [SdkTarget::Device, SdkTarget::Simulator] {
        let current = HostPackManifest::default_for(sdk);
        for missing in [None, Some(scroll), Some(margins), Some(bars)] {
            let mut data = serde_json::to_value(&current).unwrap();
            if let Some(key) = missing {
                data["hosts"][0].as_object_mut().unwrap().remove(key);
            }
            let manifest = &serde_json::from_value(data).unwrap();
            for (required, declaration) in [
                ("", ""),
                ("", r#"status-bar-animation="fade""#),
                (bars, r#"status-bar-style="auto""#),
                (bars, "system-bars-hidden=false"),
                (bars, r#"-exact-defer-system-gestures="bottom""#),
                (scroll, r#"-exact-scroll-content-inset="12px 0 -3px""#),
                (scroll, r#"-exact-scroll-inset-adjustment="never""#),
                (scroll, r#"-exact-scroll-indicator-adjustment="none""#),
                (
                    scroll,
                    r#"-exact-scroll-vertical-indicator-insets="1px 2px""#,
                ),
                (
                    scroll,
                    r#"-exact-scroll-horizontal-indicator-insets="3px 4px""#,
                ),
                (margins, r#"-exact-layout-margins="12""#),
                (margins, r#"-exact-directional-layout-margins="0 30 0 5""#),
                (
                    margins,
                    r#"-exact-preserves-superview-layout-margins="true""#,
                ),
                (
                    margins,
                    r#"-exact-insets-layout-margins-from-safe-area="false""#,
                ),
                (
                    margins,
                    r#"-exact-respects-system-minimum-layout-margins="false""#,
                ),
            ] {
                let source = format!("component App\n  view\n    scroll height=200 {declaration}\n      text \"Row\"\n");
                fs::write(app.path().join("app.contract"), source).unwrap();
                let result = classify_template(app.path(), sdk, manifest);
                let accepted = missing != Some(required);
                assert_eq!(
                    result.stampable, accepted,
                    "{sdk:?} {declaration} {:?}",
                    result.native_reasons
                );
                assert_eq!(
                    result
                        .native_reasons
                        .iter()
                        .any(|r| r.kind == format!("{required}_unlinked")),
                    !accepted
                );
            }
        }
    }
}

#[test]
fn a_split_and_hello_share_the_template_but_only_a_split_needs_its_presenter() {
    let app = TempDir::new().unwrap();
    write_hello_app(
        app.path(),
        serde_json::json!({"app":{"id":"com.example.mail","name":"Mail"}}),
    );
    let entry = app.path().join("app.contract");
    let hello = fs::read_to_string(&entry).unwrap();
    let reader = include_str!("../../../../host/linux/tests/split.contract");
    let plain = reader.replace(r#"splitCollapsed(nav, "home")"#, "true");
    for (sdk, id) in [
        (SdkTarget::Device, "dev-device"),
        (SdkTarget::Simulator, "dev-sim"),
    ] {
        let current = HostPackManifest::default_for(sdk);
        let mut json = serde_json::to_value(&current).unwrap();
        json["hosts"][0]
            .as_object_mut()
            .unwrap()
            .remove("split_presenter");
        let old = serde_json::from_value(json).unwrap();
        for (source, split, reads) in [
            (hello.as_str(), false, false),
            (plain.as_str(), true, false),
            (reader, true, true),
        ] {
            fs::write(&entry, source).unwrap();
            for (manifest, missing) in [(&current, false), (&old, true)] {
                let result = classify_template(app.path(), sdk, manifest);
                let host = result.host.unwrap();
                assert_eq!(host.host_id, id);
                assert_eq!(host.omits_split, split && missing);
                assert_eq!(
                    result.stampable,
                    !(missing && reads),
                    "{:?}",
                    result.native_reasons
                );
                assert_eq!(
                    result
                        .native_reasons
                        .iter()
                        .any(|r| r.kind == "split_reader_unlinked"
                            && r.detail.contains("splitCollapsed")),
                    missing && reads
                );
            }
        }
    }
}

#[test]
fn seeded_shared_hosts_require_a_standalone_link_for_geometry_events() {
    let app = TempDir::new().unwrap();
    write_hello_app(
        app.path(),
        serde_json::json!({"app":{"id":"com.example.rows","name":"Rows"}}),
    );
    for sdk in [SdkTarget::Device, SdkTarget::Simulator] {
        let manifest = HostPackManifest::default_for(sdk);
        for (binding, observed) in [
            ("", false),
            ("intersect=seen", true),
            ("resize=sized", true),
            ("truncationchange=clipped", true),
        ] {
            let source = format!(
                r#"component App:
  state visible = false
  action seen(e: IntersectionObserverEntry):
    visible = e.isIntersecting
  action sized(width: number, height: number):
    visible = width > 0
  action clipped(truncated: bool):
    visible = !truncated
  view:
    text "Row" height=40 {binding}
"#
            );
            fs::write(app.path().join("app.contract"), source).unwrap();
            let result = classify_template(app.path(), sdk, &manifest);
            assert_eq!(result.stampable, !observed, "{:?}", result.native_reasons);
            assert_eq!(
                result
                    .native_reasons
                    .iter()
                    .any(|r| r.kind == "geometry_unlinked"),
                observed
            );
        }
    }
}
