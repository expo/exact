//! The buttons of a push that `notification_actions` declares.
use super::*;

#[test]
#[ignore = "requires the Android SDK, Gradle, Kotlin and Java 17 or newer"]
fn a_button_answers_a_push_once_and_never_claims_an_outcome() {
    if ran_with_kotlin(
        "native_views_tests::push_answers::a_button_answers_a_push_once_and_never_claims_an_outcome",
    ) {
        return;
    }
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/notifications/tests");
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let read = |file: &str| std::fs::read_to_string(fixtures.join(file)).unwrap();
    let write = |file: &str, text: String| std::fs::write(app.join(file), text).unwrap();
    let manifest = read("push-answer/app.json");
    write("google-services.json", read("alarm/google-services.json"));
    write("app.ts", read("push-answer/app.ts"));
    let page = read("push-answer/app.contract")
        .replace(
            "use PushSubscription, ",
            "use PushEvent, PushSubscription, pushEvents, ",
        )
        .replace(
            "  mutation login",
            "  resource arrived = pushEvents() as shape PushEvent\n  mutation login",
        );
    write("app.contract", page);

    // An app without the key has neither the buttons nor their receiver.
    let mut plain: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    plain
        .as_object_mut()
        .unwrap()
        .remove("notification_actions");
    let receiver = "exact.modules.exact_notifications.PushAnswerReceiver";
    for (name, json) in [("plain", plain.to_string()), ("staged", manifest)] {
        write("app.json", json);
        let staged = dir.path().join(name);
        stage_package(&app, &staged);
        let manifest = std::fs::read_to_string(staged.join("AndroidManifest.xml")).unwrap();
        assert_eq!(manifest.contains(receiver), name == "staged", "{manifest}");
        assert_eq!(staged.join("PushAnswer.kt").exists(), name == "staged");
    }

    let staged = dir.path().join("staged");
    let doubles = ["android", "firebase", "answers"].map(|name| fixtures.join(name));
    let run = || run_staged(&staged, "exact.android.PushAnswerTestKt", &doubles);
    run();
    for (file, anchor, seeded, message) in [
        (
            "PushAnswer.kt",
            "setAuthenticationRequired(true)",
            "setAuthenticationRequired(false)",
            "a locked phone answers",
        ),
        (
            "PushAnswer.kt",
            "getSystemService(KeyguardManager::class.java).isDeviceLocked",
            "getSystemService(KeyguardManager::class.java) == null",
            "a locked phone answers",
        ),
        (
            "PushAnswer.kt",
            "Build.VERSION.SDK_INT < 31 && ",
            "",
            "a press after the unlock is lost",
        ),
        (
            "PushAnswer.kt",
            "        manager.notify(tag, 0, post(title, body).setOnlyAlertOnce(true).build())\n",
            "",
            "a second press is possible",
        ),
        (
            "PushAnswer.kt",
            "status in 200..299 || status in 400..499",
            "true",
            "a failure: the notice reads",
        ),
        (
            "PushAnswer.kt",
            "exchange.get(SECONDS,",
            "exchange.get(9 + SECONDS,",
            "before the notice",
        ),
        (
            "PushAnswer.kt",
            "?.ifEmpty { null })",
            "?: \"\")",
            "no login: the notice reads",
        ),
        (
            "PushProvider.kt",
            "data - \"answer\"",
            "data",
            "app code reads",
        ),
    ] {
        let path = staged.join(file);
        let source = std::fs::read_to_string(&path).unwrap();
        assert_eq!(source.matches(anchor).count(), 1, "{anchor}");
        std::fs::write(&path, source.replace(anchor, seeded)).unwrap();
        let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).expect_err(message);
        let error = error.downcast_ref::<String>().expect(message);
        assert!(error.contains(message), "{anchor}: {error}");
        std::fs::write(&path, source).unwrap();
    }
}
