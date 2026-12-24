//! Runs `AudioHostTest.kt` against a `MediaPlayer` that records its calls, in an app that does not
//! play in the background.

use super::{collect_files, run_checked, tools};
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

/// `classes` is a class path with the host, its framework doubles and the Kotlin library. The
/// test reads the internals of `production`. `scratch` receives the compiled classes.
pub fn check(
    kotlinc: impl Fn() -> Command,
    jdk: &tools::Jdk,
    scratch: &Path,
    classes: &OsStr,
    production: &Path,
) {
    let out = scratch.join("audio-classes");
    std::fs::create_dir(&out).unwrap();
    let hybrid = Path::new(env!("CARGO_MANIFEST_DIR"));
    let jvm = hybrid.join("tests/jvm");
    let app = hybrid.join("app/src/main/java/exact/android");
    let mut stubs = vec![jvm.join("nv_stubs/android/util/Log.java")];
    collect_files(&jvm.join("audio_stubs"), "java", None, &mut stubs);
    run_checked(
        jdk.command("javac")
            .args(["--release", "17", "-cp"])
            .arg(classes)
            .arg("-d")
            .arg(&out)
            .args(&stubs),
        "javac audio stubs",
    );
    let classes =
        std::env::join_paths(std::iter::once(out.clone()).chain(std::env::split_paths(classes)))
            .unwrap();
    run_checked(
        kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(&classes)
            .arg(format!("-Xfriend-paths={}", production.display()))
            .args([
                app.join("audio/ExactAudioHost.kt"),
                app.join("media/PlaybackServiceStub.kt"),
                app.join("media/MediaSource.kt"),
                jvm.join("AudioHostTest.kt"),
            ])
            .arg("-d")
            .arg(&out),
        "kotlinc AudioHostTest",
    );
    let output = run_checked(
        jdk.command("java")
            .arg("-cp")
            .arg(&classes)
            .arg("exact.android.AudioHostTest"),
        "java AudioHostTest",
    );
    assert!(
        output.contains("AudioHostTest passed"),
        "unexpected AudioHostTest output: {output}"
    );
}
