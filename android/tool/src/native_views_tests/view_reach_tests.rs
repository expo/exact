use crate::stage_android_native_views;

#[test]
fn a_view_that_only_a_mac_shows_needs_no_kotlin() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let kotlin = app.join("modules/desk/android");
    std::fs::create_dir_all(&kotlin).unwrap();
    let write = |path: &str, text: &str| std::fs::write(app.join(path), text).unwrap();
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.desk","name":"Desk"},"packages":["local/desk"]}"#,
    );
    write(
        "modules/desk/module.contract",
        "module:\n  view file-desk:\n    prop query: string\n  present importScans() -> string\n",
    );
    write(
        "modules/desk/android/Desk.kt",
        "package exact.local.desk\nsuspend fun importScans(context: exact.android.ExactModuleContext) = \"\"\n",
    );
    let shared = r#"use importScans, file-desk from "local/desk"
type Page = { platform: string }
component App:
  resource page = exactPage() as shape Page
  mutation scans as shape string
  action scan:
    send scans = importScans()
  view:
    column:
      if page.platform == "macos":
        file-desk query="" height=40
      button "Import" press=scan
"#;
    let stage = |source: &str, out: &str| {
        write("app.contract", source);
        let built = contract::compile_path_for_build(
            &app.join("app.contract"),
            Default::default(),
            Some("android"),
        );
        let (plan, _) = built.unwrap().compiled.0.unwrap();
        let out = dir.path().join(out);
        stage_android_native_views(&plan, &app, &out).unwrap();
        out
    };
    let mac = stage(shared, "mac");
    assert!(!mac.join("nv_entry.kt").exists());
    let calls = std::fs::read_to_string(mac.join("calls.kt")).unwrap();
    assert!(calls.contains("exact.local.desk.invokeExact"), "{calls}");
    let both = stage(&shared.replace("== \"macos\"", "!= \"ios\""), "both");
    let entry = std::fs::read_to_string(both.join("nv_entry.kt")).unwrap();
    assert!(
        entry.contains("exact.local.desk.exactModule(context)"),
        "{entry}"
    );
}
