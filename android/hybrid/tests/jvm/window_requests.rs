//! `screencapture="none"` on the windows of an activity (LLP 1172.008.001 D4).
use super::*;

#[test]
#[ignore = "requires JVM and Kotlin toolchains"]
fn a_private_element_keeps_each_window_out_of_captures_while_it_is_drawn() {
    let jdk = tools::Jdk::resolve(&["java"]);
    let android_jar = tools::android_jar(36, false);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let root = repo_root().join("android/hybrid");
    let stage =
        TempDir(std::env::temp_dir().join(format!("exact-window-requests-{}", std::process::id())));
    fs::create_dir(&stage.0).unwrap();
    let host = root.join("app/src/main/java/exact/android");
    let mut sources = vec![host.join("power/WindowRequests.kt")];
    collect_files(
        &root.join("tests/jvm/window_requests"),
        "kt",
        None,
        &mut sources,
    );
    run_checked(
        kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(std::env::join_paths([&android_jar, &stdlib]).unwrap())
            .args(sources)
            .arg("-d")
            .arg(&stage.0),
        "kotlinc WindowRequestsTest",
    );
    run_checked(
        jdk.command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&stage.0, &android_jar, &stdlib]).unwrap())
            .arg("exact.android.power.WindowRequestsTest"),
        "WindowRequestsTest",
    );
}
