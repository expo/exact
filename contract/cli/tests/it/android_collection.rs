//! The collection of an Android app: `contract build --target android` publishes its declaration
//! beside a plan like any other app's, and refuses what the Android host cannot keep.

use super::diagnostics::{diagnostics, App};
use exact_plan::collection::{Admission, CollectionPlan};

const NOTES: &str = include_str!("../../../corpus/origin-collection.contract");
const MANIFEST: &str = r#"{"app":{"id":"com.example.notes","name":"Notes"}}"#;

/// The refusal of a build for `target`, or nothing.
fn build(app: &App, target: &str) -> Option<String> {
    let args = ["app.contract", "--json", "-o", "app.plan", "--target"];
    let result = app.run(&[&args[..], &[target]].concat());
    let code = i32::from(!result.status.success());
    let found = diagnostics(&result, code);
    (code == 1).then(|| found[0].to_string())
}

#[test]
fn an_android_build_publishes_the_declaration_beside_the_plan() {
    let app = App::new("android-collection");
    app.write("app.contract", NOTES);
    app.write("app.json", MANIFEST);
    assert_eq!(build(&app, "android"), None);
    let envelope = std::fs::read(app.0.join("app.collection")).unwrap();
    let kept = CollectionPlan::decode(&envelope, Admission::Open).unwrap();
    assert_eq!(kept.declaration().name, "notes");
    let plan = std::fs::read(app.0.join("app.plan")).unwrap();
    assert_eq!(kept.plan().encode(), plan);

    let why = build(&app, "ios").unwrap();
    assert!(why.contains("lower-collection-port"), "{why}");

    app.write(
        "app.contract",
        "component App\n  view\n    text \"Hello\"\n",
    );
    assert_eq!(build(&app, "android"), None);
    assert!(!app.0.join("app.collection").exists());
}

#[test]
fn an_android_build_refuses_a_collection_that_the_host_cannot_keep() {
    const ACCOUNT: &str = include_str!("../../../tests/fixtures/account/app.contract");
    const SIGN_IN: &str = include_str!("../../../tests/fixtures/account/app.json");
    let asks = NOTES.replacen(
        "component Notes:\n",
        "source asked() -> Note:\n  url \"https://example.com/note\"\ncomponent Notes:\n  resource first = asked() as shape Note\n",
        1,
    );
    for (source, manifest, file, why) in [
        (NOTES, None, None, "Set `app.id` in app.json"),
        (
            ACCOUNT,
            Some(SIGN_IN),
            None,
            "Remove `partition account keep-sealed`",
        ),
        (NOTES, Some(MANIFEST), Some("app.ts"), "beside `app.ts`"),
        (
            NOTES,
            Some(MANIFEST),
            Some("delivery.json"),
            "Remove delivery.json",
        ),
        (&asks, Some(MANIFEST), None, "Remove the source"),
    ] {
        let app = App::new("android-collection-refused");
        app.write("app.contract", source);
        if let Some(manifest) = manifest {
            app.write("app.json", manifest);
        }
        if let Some(file) = file {
            app.write(file, "");
        }
        let refused = build(&app, "android").expect(why);
        assert!(refused.contains(why), "{why}: {refused}");
        assert!(refused.contains(r#""col":1"#), "{refused}");
        assert!(!app.0.join("app.plan").exists() && !app.0.join("app.collection").exists());
    }
}
