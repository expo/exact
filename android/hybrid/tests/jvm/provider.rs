use super::{collect_files, repo_root, run_checked, tools, TempDir};
use std::fs;
use std::path::PathBuf;

/// Runs the test of an installed provider against its framework doubles.
pub fn run(module: &str, provider: &str) {
    let name = provider.to_ascii_lowercase();
    let package = module.replace('-', "_");
    let root = repo_root();
    let hybrid = root.join("android/hybrid");
    let mut sources = vec![
        hybrid.join("app/src/main/java/exact/android/nativeviews/ExactNativeApi.kt"),
        root.join(format!(
            "modules/schema/src/local/install/{module}/{provider}.kt"
        )),
    ];
    collect_files(
        &hybrid.join("tests/jvm").join(&name),
        "kt",
        None,
        &mut sources,
    );
    if name == "audio" {
        sources.push(hybrid.join("tests/jvm/speech/Context.kt"));
    }
    if name != "speech" {
        sources.push(hybrid.join("tests/jvm/speech/Looper.kt"));
    }
    check(
        &format!("{provider}Test"),
        &format!("exact.local.{package}"),
        &sources,
    );
}

/// The writer's JNI object is in its file. The test has its own, so that no library is needed.
pub fn clipboard_writer() {
    let root = repo_root();
    let hybrid = root.join("android/hybrid");
    let writer = hybrid.join("app/src/main/java/exact/android/clipboard/ExactClipboardWriter.kt");
    let source = fs::read_to_string(writer).unwrap();
    let class = source.find("internal class ExactClipboardWriter").unwrap();
    let object = source.find("internal object ClipboardNative").unwrap();
    let stage = TempDir(
        std::env::temp_dir().join(format!("exact-clipboard-writer-{}", std::process::id())),
    );
    fs::create_dir(&stage.0).unwrap();
    let staged = stage.0.join("ExactClipboardWriter.kt");
    fs::write(&staged, [&source[..object], &source[class..]].concat()).unwrap();
    let doubles = root.join("modules/packages/clipboard/tests/android-write");
    let sources = [
        staged,
        root.join("modules/packages/clipboard/android/ClipboardText.kt"),
        doubles.join("Content.kt"),
        doubles.join("Framework.kt"),
        hybrid.join("tests/jvm/url/Log.kt"),
        hybrid.join("tests/jvm/clipboard/ClipboardWriterTest.kt"),
    ];
    check("ClipboardWriterTest", "exact.android", &sources);
}

pub fn camera() {
    let root = repo_root();
    let mut sources =
        vec![root
            .join("android/hybrid/app/src/main/java/exact/android/nativeviews/ExactNativeApi.kt")];
    for path in [
        "modules/schema/src/local/install/camera",
        "android/hybrid/tests/jvm/camera",
    ] {
        collect_files(&root.join(path), "kt", None, &mut sources);
    }
    check("CameraTest", "exact.local.camera", &sources);
}

/// Compiles the sources, in which a framework double hides the class of Android, and runs the
/// `main` of `test`.
pub fn check(test: &str, package: &str, sources: &[PathBuf]) {
    let jdk = tools::Jdk::resolve(&["java"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let sdk = tools::android_jar(36, true);
    let stage = TempDir(std::env::temp_dir().join(format!("exact-{test}-{}", std::process::id())));
    fs::create_dir(&stage.0).unwrap();
    let jar = stage.0.join("test.jar");
    run_checked(
        kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(std::env::join_paths([&sdk, &stdlib]).unwrap())
            .args(sources)
            .arg("-d")
            .arg(&jar),
        &format!("kotlinc {test}"),
    );
    let output = run_checked(
        jdk.command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&jar, &stdlib, &sdk]).unwrap())
            .arg(format!("{package}.{test}Kt")),
        &format!("java {test}"),
    );
    assert!(output.contains(&format!("{test} passed")), "{output}");
}
