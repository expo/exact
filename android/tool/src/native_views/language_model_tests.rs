use super::{activity_types, android_plan, ran_with_kotlin, run_staged};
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
    let app = dir.path().join("app");
    fs::create_dir(&app).unwrap();
    fs::copy(fixtures.join("chat/app.json"), app.join("app.json")).unwrap();
    let chat = fs::read_to_string(fixtures.join("chat/app.contract")).unwrap();
    let source = chat
        .replace("use availability", "use downloadModel, availability")
        .replace(
            "  action ask:",
            "  mutation downloaded as shape bool\n  action install:\n    send downloaded = downloadModel()\n  action ask:",
        )
        .replace(
            "          text reason",
            r#"          text reason
          if status.availability == "downloadable":
            button "Download model" press=install"#,
        );
    fs::write(app.join("app.contract"), source).unwrap();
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
    for (maps, push, keys) in [
        (false, false, None),
        (false, false, Some("signal")),
        (false, false, Some("immediate")),
        (true, true, Some("signal")),
        (true, false, None),
        (false, true, None),
        (true, true, None),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        let staged = dir.path().join("staged");
        write_app(&app, maps, push, keys);
        let plan = android_plan(&app);
        crate::check_manifests(&plan, &app, 29).unwrap();
        let offline = !maps && !push && keys.is_some();
        crate::native_views::stage_or_check(&plan, &app, Some(&staged), None, offline).unwrap();
        assert_eq!(staged.join("Details.kt").exists(), keys == Some("signal"));
        assert_eq!(
            staged.join("Immediate.kt").exists(),
            keys == Some("immediate")
        );
        let manifest = fs::read_to_string(staged.join("AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("com.google.android.apps.aicore.service.BIND_SERVICE"));
        assert_eq!(manifest.contains("android.permission.INTERNET"), !offline);
        assert_eq!(
            manifest.contains("android.permission.ACCESS_NETWORK_STATE"),
            !offline
        );
        assert_eq!(manifest.contains("JobInfoSchedulerService"), push);
        assert_eq!(
            manifest.contains("AlarmManagerSchedulerBroadcastReceiver"),
            push
        );
        assert_eq!(staged.join("jni/libmaplibre.so").exists(), maps);
    }
    share_with_local_sdk();
}

#[test]
fn preflight_accepts_only_removals_covered_by_the_transport_archives() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    write_app(&app, false, false, None);
    let plan = android_plan(&app);
    let manifest = app.join("android/AndroidManifest.xml");
    let xml = fs::read_to_string(&manifest).unwrap();
    let check = |selector: &str| {
        fs::write(
            &manifest,
            xml.replace(
                "tools:node",
                &format!(r#"tools:selector="{selector}" tools:node"#),
            ),
        )
        .unwrap();
        crate::check_manifests(&plan, &app, 29)
    };
    crate::check_manifests(&plan, &app, 29).unwrap();
    check("com.google.android.datatransport.runtime").unwrap();
    let error = check("example.other").unwrap_err();
    assert!(
        error.contains("from example.other matched 0 declarations"),
        "{error}"
    );
}

#[test]
fn release_pins_the_shared_project_for_each_package() {
    let dir = tempfile::tempdir().unwrap();
    let hashes = |name: &str, maps, push, keys| {
        let app = dir.path().join(name);
        write_app(&app, maps, push, keys);
        crate::native_views::inspect(&app, &android_plan(&app))
            .unwrap()
            .implementations
    };
    let all = hashes("all", true, true, Some("signal"));
    let without_keys = hashes("map-push", true, true, None);
    let without_maps = hashes("push-keys", false, true, Some("signal"));
    for id in ["@exact/language-model", "@exact/maps"] {
        assert_ne!(all[id], without_keys[id], "{id}");
    }
    for id in ["@exact/notifications", "@exact/passkeys"] {
        assert_ne!(all[id], without_maps[id], "{id}");
    }
}

#[test]
fn the_model_receipt_tracks_only_a_selected_shared_lock() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    write_app(&app, false, false, None);
    let plan = android_plan(&app);
    let model = || {
        crate::native_views::inspect(&app, &plan)
            .map(|r| r.implementations["@exact/language-model"].clone())
    };
    let stock = model().unwrap();
    let sdk = app.join("modules/news/android/SDK");
    fs::create_dir_all(sdk.join("gradle")).unwrap();
    let lock = sdk.join("gradle.lockfile");
    let checksums = sdk.join("gradle/verification-metadata.xml");
    let prompt = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/language-model/android/prompt");
    let pins = fs::read_to_string(prompt.join("gradle.lockfile")).unwrap();
    let xml = fs::read_to_string(prompt.join("gradle/verification-metadata.xml")).unwrap();
    fs::write(&checksums, &xml).unwrap();
    fs::write(&lock, &pins).unwrap();
    assert_eq!(model().unwrap(), stock);
    let shared = pins.replace("=runtimeClasspath", "=exactLanguageModel,runtimeClasspath");
    fs::write(&lock, shared.replace("core:1.9.0=", "core:1.15.0=")).unwrap();
    assert_ne!(model().unwrap(), stock);
    fs::write(&lock, shared.replacen(",runtimeClasspath", "", 1)).unwrap();
    let error = model().unwrap_err();
    assert!(
        error.contains("local/news") && error.contains("exactLanguageModel"),
        "{error}"
    );
    fs::write(&lock, &shared).unwrap();
    fs::remove_file(&checksums).unwrap();
    let error = model().unwrap_err();
    assert!(
        error.contains("local/news: supply android/SDK/gradle/verification-metadata.xml"),
        "{error}"
    );
}

#[test]
fn only_one_local_sdk_can_lock_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    write_app(&app, false, false, None);
    let mut config = crate::hybrid_verify::app_config(&app).unwrap();
    config["packages"]
        .as_array_mut()
        .unwrap()
        .push("local/sport".into());
    config["link"] = serde_json::json!(["local/news", "local/sport"]);
    fs::write(app.join("app.json"), config.to_string()).unwrap();
    let prompt = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/language-model/android/prompt");
    let pins = fs::read_to_string(prompt.join("gradle.lockfile")).unwrap();
    for name in ["news", "sport"] {
        let module = app.join("modules").join(name);
        let sdk = module.join("android/SDK");
        fs::create_dir_all(sdk.join("gradle")).unwrap();
        fs::write(
            module.join("module.contract"),
            "module:\n  async read() -> string\n",
        )
        .unwrap();
        fs::write(
            module.join("android/Read.kt"),
            format!("package exact.local.{name}\n"),
        )
        .unwrap();
        fs::write(
            sdk.join("gradle.lockfile"),
            pins.replace("=runtimeClasspath", "=exactLanguageModel,runtimeClasspath"),
        )
        .unwrap();
        fs::copy(
            prompt.join("gradle/verification-metadata.xml"),
            sdk.join("gradle/verification-metadata.xml"),
        )
        .unwrap();
    }
    let plan = android_plan(&app);
    let inspected = crate::native_views::inspect(&app, &plan).map(|_| ());
    for refused in [crate::check_manifests(&plan, &app, 29), inspected] {
        let error = refused.unwrap_err();
        assert!(
            error.contains("local/news and local/sport both lock exactLanguageModel"),
            "{error}"
        );
    }
}

fn share_with_local_sdk() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    write_app(&app, false, false, None);
    let prompt = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/language-model/android/prompt");
    let sdk = app.join("modules/news/android/SDK");
    fs::create_dir(&sdk).unwrap();
    for file in ["build.gradle", "settings.gradle"] {
        fs::copy(prompt.join(file), sdk.join(file)).unwrap();
    }
    fs::write(
        sdk.join("sdk.gradle"),
        "dependencies {
            runtimeClasspath 'androidx.core:core:1.15.0'
            runtimeClasspath 'androidx.concurrent:concurrent-futures:1.2.0'
            runtimeClasspath 'androidx.lifecycle:lifecycle-viewmodel:2.5.1'
            runtimeClasspath 'com.google.guava:guava:33.6.0-android'
        }",
    )
    .unwrap();
    let output = std::process::Command::new("gradle")
        .current_dir(&sdk)
        .args([
            "--no-daemon",
            "--max-workers=2",
            "--write-locks",
            "--write-verification-metadata",
            "sha256",
            "dependencies",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::copy(
        prompt.join("AndroidManifest.xml"),
        app.join("android/AndroidManifest.xml"),
    )
    .unwrap();
    let mut config = crate::hybrid_verify::app_config(&app).unwrap();
    config["android"]["permissions"] =
        serde_json::json!(["com.google.android.apps.aicore.service.BIND_SERVICE"]);
    fs::write(app.join("app.json"), config.to_string()).unwrap();
    let staged = dir.path().join("staged");
    crate::native_views::stage_or_check(&android_plan(&app), &app, Some(&staged), None, true)
        .unwrap();
    let inventory: serde_json::Value =
        serde_json::from_slice(&fs::read(staged.join("ExactLibraries.json")).unwrap()).unwrap();
    let core: Vec<_> = inventory["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["module"] == "androidx.core:core")
        .collect();
    for pin in &core {
        assert_eq!(pin["version"], "1.15.0");
        assert_eq!(pin["digest"], core[0]["digest"]);
    }
    for id in ["local/news", "@exact/language-model"] {
        assert!(core
            .iter()
            .any(|a| a["via"].as_str().unwrap().starts_with(id)));
    }
}

fn write_app(app: &Path, maps: bool, push: bool, keys: Option<&str>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules/packages");
    let alarm = root.join("notifications/tests/alarm");
    fs::create_dir(app).unwrap();
    let mut config = if push {
        fs::copy(
            alarm.join("google-services.json"),
            app.join("google-services.json"),
        )
        .unwrap();
        crate::hybrid_verify::app_config(&alarm).unwrap()
    } else {
        serde_json::json!({"app":{"id":"dev.exact.alarm","name":"Map"},"packages":[], "grants":[]})
    };
    let mut imports =
        String::from(r#"use availability, LanguageModelAvailability from "@exact/language-model""#);
    let mut fields =
        String::from("  resource model = availability() as shape LanguageModelAvailability");
    let mut view = String::from("      text model.availability");
    let packages = config["packages"].as_array_mut().unwrap();
    packages.push("@exact/language-model".into());
    if !maps && !push && keys.is_none() {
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
            r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android"
                xmlns:tools="http://schemas.android.com/tools">
                <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" tools:node="remove"/>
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
    if let Some(keys) = keys {
        config["packages"]
            .as_array_mut()
            .unwrap()
            .push("@exact/passkeys".into());
        config["grants"]
            .as_array_mut()
            .unwrap()
            .push("passkeys".into());
        let (call, result, args) = match keys {
            "signal" => (
                "signalCurrentUserDetails",
                "PasskeyUpdate",
                r#"rpId="example.org", userId="AQID", name="login", displayName="Account""#,
            ),
            "immediate" => (
                "get",
                "PasskeyResult",
                r#"options="{}", preferImmediatelyAvailableCredentials=true"#,
            ),
            _ => unreachable!(),
        };
        imports.push_str(&format!("\nuse {call}, {result} from \"@exact/passkeys\""));
        fields.push_str(&format!("\n  mutation signed as shape {result}\n  action sign:\n    send signed = {call}({args})"));
        view.push_str("\n      button \"Sign in\" press=sign");
    }
    let source = format!("{imports}\ncomponent App:\n{fields}\n  view:\n    column:\n{view}\n");
    fs::write(app.join("app.json"), config.to_string()).unwrap();
    fs::write(app.join("app.contract"), source).unwrap();
}
