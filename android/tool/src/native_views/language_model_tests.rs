use super::{activity_types, android_plan, ran_with_kotlin, run_staged, stage_package};
use std::{fs, path::Path};

#[test]
#[ignore = "requires the Android SDK, Kotlin and Gradle"]
fn links_offline_and_retires_the_client() {
    if ran_with_kotlin("native_views_tests::language_model::links_offline_and_retires_the_client") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules/packages/language-model/tests");
    let app = fixtures.join("chat");
    let staged = dir.path().join("chat");
    let plan = android_plan(&app);
    crate::native_views::stage_or_check(&plan, &app, Some(&staged), None, true).unwrap();
    let manifest = fs::read_to_string(staged.join("AndroidManifest.xml")).unwrap();
    assert!(manifest.contains("com.google.android.apps.aicore.service.BIND_SERVICE"));
    assert!(manifest.contains("com.google.android.aicore"));
    assert!(!manifest.contains("android.permission.INTERNET"));
    assert!(!manifest.contains("android.permission.ACCESS_NETWORK_STATE"));
    run_staged(
        &staged,
        "exact.android.ModelTestKt",
        &[fixtures.join("android"), activity_types(dir.path())],
    );
}

#[test]
#[ignore = "requires the Android SDK, Kotlin and Gradle"]
fn shares_libraries_with_maps_and_push() {
    if ran_with_kotlin("native_views_tests::language_model::shares_libraries_with_maps_and_push") {
        return;
    }
    let alarm = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/notifications/tests/alarm");
    for (maps, push) in [(false, false), (true, false), (false, true), (true, true)] {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        fs::create_dir(&app).unwrap();
        let staged = dir.path().join("staged");
        let mut config = if push {
            fs::copy(
                alarm.join("google-services.json"),
                app.join("google-services.json"),
            )
            .unwrap();
            crate::hybrid_verify::app_config(&alarm).unwrap()
        } else {
            serde_json::json!({"app":{"id":"dev.exact.alarm","name":"Map"},"packages":[]})
        };
        let mut imports = String::from(
            r#"use availability, LanguageModelAvailability from "@exact/language-model""#,
        );
        let mut fields =
            String::from("  resource model = availability() as shape LanguageModelAvailability");
        let mut view = String::from("      text model.availability");
        let packages = config["packages"].as_array_mut().unwrap();
        packages.push("@exact/language-model".into());
        if !maps && !push {
            let module = app.join("modules/news");
            fs::create_dir_all(module.join("android")).unwrap();
            fs::write(
                module.join("module.contract"),
                "module:\n  async read() -> string\n",
            )
            .unwrap();
            fs::write(module.join("android/Read.kt"), "package exact.local.news\n").unwrap();
            packages.push("local/news".into());
            config["link"] = serde_json::json!(["local/news"]);
            config["android"]["permissions"] = serde_json::json!(["android.permission.INTERNET"]);
            fs::create_dir(app.join("android")).unwrap();
            fs::write(
                app.join("android/AndroidManifest.xml"),
                r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android">
                <uses-permission android:name="android.permission.INTERNET"/>
            </manifest>"#,
            )
            .unwrap();
        } else if maps {
            packages.push("@exact/maps".into());
            config["config"]["@exact/maps"]["styleUrl"] = "https://example.com/style.json".into();
            imports.push_str("\nuse Map, MapCenter from \"@exact/maps\"");
            fields.push_str("\n  state center = MapCenter(latitude=1, longitude=1)");
            view.push_str("\n      map width=100 height=100 center=center zoom=12");
        }
        if push {
            imports.push_str("\nuse pushEvents, PushEvent from \"@exact/notifications\"");
            fields.push_str("\n  resource arrived = pushEvents() as shape PushEvent");
            view.push_str("\n      text arrived.title");
        }
        let source = format!("{imports}\ncomponent App:\n{fields}\n  view:\n    column:\n{view}\n");
        fs::write(app.join("app.json"), config.to_string()).unwrap();
        fs::write(app.join("app.contract"), source).unwrap();
        stage_package(&app, &staged);
        let manifest = fs::read_to_string(staged.join("AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("com.google.android.apps.aicore.service.BIND_SERVICE"));
        assert!(manifest.contains("android.permission.INTERNET"));
        assert!(manifest.contains("android.permission.ACCESS_NETWORK_STATE"));
        assert_eq!(manifest.contains("JobInfoSchedulerService"), push);
        assert_eq!(
            manifest.contains("AlarmManagerSchedulerBroadcastReceiver"),
            push
        );
        assert_eq!(staged.join("jni/libmaplibre.so").exists(), maps);
    }
}
