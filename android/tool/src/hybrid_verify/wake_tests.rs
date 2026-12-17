use super::verify;

#[test]
fn wake_needs_both_sides_of_the_reader_only_when_selected() {
    for held in [false, true] {
        let prop = if held { " wakelock=\"screen\"" } else { "" };
        let plan =
            contract::compile(&format!("component App:\n  view:\n    column{prop}\n")).unwrap();
        for class in [false, true] {
            let classes = class
                .then(|| "exact.android.power.WakeNative".to_owned())
                .into_iter()
                .collect();
            for kind in ["T", "U"] {
                let symbol =
                    format!("00000100 {kind} Java_exact_android_power_WakeNative_takeDelta");
                assert_eq!(
                    verify(&plan, false, &classes, &symbol).is_ok(),
                    held == class && held == (kind == "T")
                );
            }
        }
    }
}

#[test]
fn open_url_requires_both_sides_of_the_bridge_and_hello_links_neither() {
    let open = contract::compile(
        "component App:\n  action go:\n    openURL(\"app-settings:\")\n  view:\n    button press=go:\n      text \"Settings\"\n",
    ).unwrap();
    let hello = contract::compile_path(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/hello/app.contract"),
    )
    .unwrap();
    for (plan, required) in [(&open, true), (&hello, false)] {
        for class in [false, true] {
            let classes = class
                .then(|| "exact.android.OpenUrlNative".to_owned())
                .into_iter()
                .collect();
            for exported in [false, true] {
                let symbol = if exported {
                    "00000100 T Java_exact_android_OpenUrlNative_take"
                } else {
                    ""
                };
                assert_eq!(
                    verify(plan, false, &classes, symbol).is_ok(),
                    required == class && required == exported
                );
            }
        }
    }
}

#[test]
fn root_settings_require_both_the_class_and_export_only_for_persisted_slots() {
    for persist in [false, true] {
        let marker = if persist { " persist" } else { "" };
        let plan = contract::compile(&format!(
            "component App\n  state count = 0{marker}\n  view\n    text `${{count}}`\n"
        ))
        .unwrap();
        for class in [false, true] {
            let classes = class
                .then(|| "exact.android.SettingsNative".to_owned())
                .into_iter()
                .collect();
            for kind in ["T", "U"] {
                let symbol = format!("00000100 {kind} Java_exact_android_SettingsNative_createApp");
                assert_eq!(
                    verify(&plan, false, &classes, &symbol).is_ok(),
                    persist == class && persist == (kind == "T")
                );
            }
        }
    }
}
