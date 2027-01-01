use super::{cargo, repo_root, sdk_root, ts_tools};
use std::{fs, path::PathBuf, process::Command};

#[test]
#[ignore = "builds two signed Android APKs with the SDK and Kotlin compiler"]
fn root_manifest_survives_the_last_kotlin_call() {
    let dir = tempfile::tempdir().unwrap();
    let tools = std::env::var_os("EXACT_TS_TOOLS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let driver = cargo::tool(
                &repo_root(),
                "exact-ts-build",
                &[
                    "--offline",
                    "--profile",
                    "host-dev",
                    "--bin",
                    "exact-ts-build",
                ],
            );
            ts_tools(dir.path(), &driver)
        });
    let app = dir.path().join("probe");
    fs::create_dir(&app).unwrap();
    let library = dir.path().join("library");
    fs::create_dir_all(library.join("res/xml")).unwrap();
    fs::write(
        library.join("AndroidManifest.xml"),
        r#"<manifest package="example.network"/>"#,
    )
    .unwrap();
    fs::write(
        library.join("res/xml/trial_network.xml"),
        "<network-security-config/>",
    )
    .unwrap();
    assert!(Command::new("jar")
        .arg("cf")
        .arg(app.join("network.aar"))
        .arg("-C")
        .arg(&library)
        .arg(".")
        .status()
        .unwrap()
        .success());
    fs::write(app.join("app.json"), r#"{"app":{"id":"dev.exact.manifest","name":"Manifest"},"code":{"kotlin":{"libraries":["network.aar"]}}}"#).unwrap();
    fs::write(
        app.join("app.ts"),
        "export function other() { return \"ok\"; }",
    )
    .unwrap();
    fs::write(
        app.join("app.kt"),
        r#"import exact.app.*
class App {
    fun deviceVersion(): String = "Android API " + android.os.Build.VERSION.SDK_INT
}
val exactApp = exactExport(::App, "deviceVersion")
"#,
    )
    .unwrap();
    fs::write(
        app.join("AndroidManifest.xml"),
        r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android">
  <application android:largeHeap="true" android:networkSecurityConfig="@xml/trial_network"/>
</manifest>"#,
    )
    .unwrap();
    let apk = dir.path().join("app.apk");
    let aapt = fs::read_dir(sdk_root().join("build-tools"))
        .unwrap()
        .map(|entry| entry.unwrap().path().join("aapt2"))
        .filter(|path| path.is_file())
        .max()
        .unwrap();
    for (binding, text) in [
        (
            "  resource label = deviceVersion() as shape string\n",
            "      text label\n",
        ),
        ("", ""),
    ] {
        fs::write(app.join("app.contract"), format!(
            "component App:\n  resource b = other() as shape string\n{binding}  view:\n    column:\n      text b\n{text}"
        )).unwrap();
        assert!(Command::new(repo_root().join("android/hybrid/build.sh"))
            .arg(&app)
            .args(["--abis", "arm64-v8a", "--profile", "host-dev", "--out"])
            .arg(&apk)
            .env("EXACT_TS_TOOLS_DIR", &tools)
            .env("EXACT_APP_CODE_WORK", dir.path().join("work"))
            .status()
            .unwrap()
            .success());
        let dump = Command::new(&aapt)
            .args(["dump", "xmltree"])
            .arg(&apk)
            .args(["--file", "AndroidManifest.xml"])
            .output()
            .unwrap();
        let xml = String::from_utf8(dump.stdout).unwrap();
        assert!(
            dump.status.success()
                && xml.contains("networkSecurityConfig(")
                && xml
                    .lines()
                    .any(|line| line.contains("largeHeap(") && line.ends_with("true")),
            "{binding:?}: {xml}"
        );
    }
}
