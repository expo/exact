use super::*;

#[test]
#[ignore = "loads the selected hybrid JNI library into the desktop JVM"]
fn a_reminder_tap_activates_the_root_once() {
    let jdk = tools::Jdk::resolve(&["java"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let sdk = tools::android_jar(36, false);
    let root = repo_root().join("android/hybrid");
    let tests = repo_root().join("modules/packages/notifications/tests");
    let stage = TempDir(std::env::temp_dir().join(format!("exact-tap-{}", std::process::id())));
    fs::create_dir(&stage.0).unwrap();
    run_checked(
        kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(std::env::join_paths([&sdk, &stdlib]).unwrap())
            .arg(root.join("app/src/main/java/exact/android/local/ReminderClicks.kt"))
            .arg(root.join("tests/jvm/url/Native.kt"))
            .arg(root.join("tests/jvm/reminders"))
            .arg(tests.join("android/Json.kt"))
            .arg("-d")
            .arg(&stage.0),
        "compile reminder delivery",
    );

    let source = r#"use scheduleLocal, notificationclick, NotificationEvent from "@exact/notifications"
component App:
  action receive(e: NotificationEvent):
    scheduleLocal(id=e.id, title=e.title, body=e.body)
  view:
    column notificationclick=receive:
      text "Visitor"
"#;
    let app = stage.0.join("app.contract");
    fs::copy(tests.join("clicks/app.json"), stage.0.join("app.json")).unwrap();
    fs::write(&app, source).unwrap();
    let plan = stage.0.join("app.plan");
    let build =
        contract::compile_path_for_build(&app, Default::default(), Some("android")).unwrap();
    fs::write(&plan, build.compiled.0.unwrap().0.encode()).unwrap();
    run_checked(
        jdk.command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&stage.0, &stdlib, &sdk]).unwrap())
            .arg("exact.android.TapKt")
            .arg(std::env::var_os("EXACT_ANDROID_JNI").unwrap())
            .arg(plan),
        "deliver reminder",
    );
}
