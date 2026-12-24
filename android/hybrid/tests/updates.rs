//! The Kotlin side of signed updates (LLP 1030.006). `android/delivery` tests the native side.

#[path = "jvm/tools.rs"]
mod tools;

use std::path::{Path, PathBuf};
use std::process::Command;

const HOST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/app/src/main/java/exact/android"
);

fn read(name: &str) -> String {
    let path = Path::new(HOST).join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Names a way for anything but the APK and the verified store to choose a release.
fn outside_input(source: &str) -> Option<&'static str> {
    [
        "intent",
        "Extra",
        "Uri",
        "getProperty",
        "getenv",
        "Settings.",
        "external",
        "registerReceiver",
    ]
    .into_iter()
    .find(|input| source.contains(input))
}

#[test]
fn only_the_apk_and_the_store_choose_a_release() {
    let files = [
        "delivery/ExactDelivery.kt",
        "delivery/PriorExit.kt",
        "delivery/UpdateDownload.kt",
    ]
    .map(read);
    for source in &files {
        assert_eq!(outside_input(source), None);
    }
    let [delivery, _, download] = &files;
    let origin = r#"URL(JSONObject(String(bootstrap)).getString("origin"))"#;
    let bootstrap = r#"val bootstrap = app.assets.open("delivery.json").use { it.readBytes() }"#;
    assert!(download.contains(bootstrap) && download.contains(origin));
    assert!(delivery.contains(r#"DeliveryNative.open("#));
    assert!(
        delivery.contains(r#"asset("delivery.json"), asset("delivery-assets.json"), root.path"#)
    );

    let seeded = download.replace(origin, r#"URL(app.intent.getStringExtra("origin"))"#);
    assert_eq!(outside_input(&seeded), Some("intent"));

    // The activity reads the plan and what goes with it from the selected release alone.
    let activity = read("ExactActivity.kt");
    let plan = r#"files.open("app.plan")"#;
    assert_eq!(activity.matches("\"app.plan\"").count(), 1);
    assert!(activity.contains(plan));
}

fn run(command: &mut Command, label: &str) -> std::process::Output {
    let output = command
        .output()
        .unwrap_or_else(|e| panic!("spawn {label}: {e}"));
    println!(
        "{label}: {}{}",
        tools::diagnostic(&output.stdout),
        tools::diagnostic(&output.stderr)
    );
    output
}

fn walk(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path, ext));
        } else if path.extension().is_some_and(|e| e == ext) {
            files.push(path);
        }
    }
    files
}

#[test]
#[ignore = "compiles the Kotlin host with updates against Android 36 and runs UpdatesTest on the JVM"]
fn the_update_client_compiles_and_passes_on_the_jvm() {
    let jdk = tools::Jdk::resolve(&["java", "javac"]);
    let android = tools::android_jar(36, false);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let hybrid = Path::new(env!("CARGO_MANIFEST_DIR"));
    let stage = tempfile::tempdir().unwrap();
    let [shell, stubs, host, seeded, test] =
        ["shell", "stubs", "host", "seeded", "test"].map(|name| {
            let dir = stage.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            dir
        });
    let path = |parts: &[&Path]| std::env::join_paths(parts).unwrap();
    let javac = |classpath: &[&Path], out: &Path, sources: &[PathBuf]| {
        let mut command = jdk.command("javac");
        command
            .args(["--release", "17", "-cp"])
            .arg(path(classpath));
        assert!(run(command.arg("-d").arg(out).args(sources), "javac")
            .status
            .success());
    };
    let kotlin = |classpath: &[&Path], out: &Path, sources: &[PathBuf]| {
        let mut command = kotlinc();
        command
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(path(classpath))
            // The seeded file uses the internals of the host it replaces a part of.
            .arg(format!("-Xfriend-paths={}", host.display()));
        assert!(run(command.arg("-d").arg(out).args(sources), "kotlinc")
            .status
            .success());
    };

    javac(
        &[&android],
        &shell,
        &walk(&hybrid.join("../shell/java"), "java"),
    );
    // The host with updates and every other optional part.
    let mut kt = walk(Path::new(HOST), "kt");
    kt.retain(|path| !path.to_str().unwrap().ends_with("Stub.kt"));
    kt.extend(["ExactProtocolStub.kt", "ExactControlsStub.kt"].map(|n| Path::new(HOST).join(n)));
    kt.push(hybrid.join("../../modules/packages/clipboard/android/ClipboardText.kt"));
    kt.push(hybrid.join("tests/jvm/url/Grants.kt"));
    kotlin(&[&android, &shell, &stdlib], &host, &kt);

    let from_apk = read("delivery/ExactDelivery.kt").replacen(
        r#"files[name] ?: throw FileNotFoundException("The update has no $name")"#,
        "files[name] ?: return apk.open(name)",
        1,
    );
    assert!(from_apk.contains("?: return apk.open(name)"));
    let seed = stage.path().join("ExactDelivery.kt");
    std::fs::write(&seed, from_apk).unwrap();
    kotlin(&[&host, &android, &shell, &stdlib], &seeded, &[seed]);

    javac(
        &[&android],
        &stubs,
        &[hybrid.join("tests/updates/AssetManager.java")],
    );
    javac(
        &[&stubs, &host, &android, &stdlib],
        &test,
        &[hybrid.join("tests/updates/UpdatesTest.java")],
    );
    let passes = |host: &[&Path]| {
        let mut classpath = vec![test.as_path(), stubs.as_path()];
        classpath.extend(host);
        classpath.extend([android.as_path(), stdlib.as_path()]);
        let mut command = jdk.command("java");
        command
            .arg("-cp")
            .arg(path(&classpath))
            .arg("exact.android.UpdatesTest");
        let output = run(&mut command, "UpdatesTest");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    assert!(passes(&[&host]).0);
    let (passed, stderr) = passes(&[&seeded, &host]);
    assert!(!passed && stderr.contains("never runs with a file of the APK"));
}
