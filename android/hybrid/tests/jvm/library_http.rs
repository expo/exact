//! Real JVM verification of `LibraryHttp.kt` + `LibraryHttpEngine.kt` compilation and runtime
//! invariants (200 concurrent requests, connection reuse, no redirect following, write
//! at-most-once on closed keep-alive connections, Idle vs LimitMs vs None timeouts, >16 MiB body).
use super::*;

#[test]
#[ignore = "compiles LibraryHttp.kt and LibraryHttpEngine.kt with kotlinc and runs LibraryHttpTest on the JVM"]
fn library_http_pool_verifies_reuse_redirects_writes_and_timeouts() {
    let jdk = tools::Jdk::resolve(&["java"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let android_jar = tools::android_jar(36, true);
    let root = repo_root().join("android/hybrid");
    let host = root.join("app/src/main/java/exact/android");
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let stage = TempDir(
        std::env::temp_dir().join(format!("exact-library-http-{}-{nanos}", std::process::id())),
    );
    fs::create_dir_all(&stage.0).unwrap();
    let classes = stage.0.join("classes");
    run_checked(
        kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect"])
            .arg("-cp")
            .arg(std::env::join_paths([&stdlib, &android_jar]).unwrap())
            .arg(host.join("appcode/LibraryHttp.kt"))
            .arg(host.join("appcode/LibraryHttpEngine.kt"))
            .arg(root.join("tests/jvm/LibraryHttpTest.kt"))
            .arg("-d")
            .arg(&classes),
        "kotlinc LibraryHttp",
    );
    names_no_settings_stub(&classes, "LibraryHttpTest");
    let stdout = run_checked(
        jdk.command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&classes, &stdlib, &android_jar]).unwrap())
            .arg("exact.android.LibraryHttpTest"),
        "java LibraryHttpTest",
    );
    println!("{stdout}");
    assert!(
        stdout.lines().any(|line| line == "LibraryHttpTest passed"),
        "{stdout}"
    );
}
