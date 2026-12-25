use super::{check_stage, is_host_asset};
use sha2::Digest;
use std::fs;

#[test]
fn seeded_a_play_stage_holds_exactly_the_assets_of_its_libraries() {
    let digest = |data: &[u8]| format!("{:x}", sha2::Sha256::digest(data));
    let files = serde_json::json!({
        "assets/map/style.json": digest(b"style"),
        "assets/sign.html": digest(b"page"),
        "librender.so": digest(b"code"),
    });
    let both = serde_json::to_vec(&serde_json::json!(["digest", [], [], files])).unwrap();
    let stage = tempfile::tempdir().unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir_all(assets.join("map")).unwrap();
    for (name, data) in [
        ("map/style.json", "style"),
        ("sign.html", "page"),
        ("app.plan", "plan"),
    ] {
        fs::write(assets.join(name), data).unwrap();
    }
    check_stage(stage.path(), Some(&both)).unwrap();
    for (receipt, name) in [
        (None, "assets/map/style.json"),
        (Some(&both[..]), "assets/sign.html"),
    ] {
        fs::write(assets.join("sign.html"), "other").unwrap();
        let error = check_stage(stage.path(), receipt).unwrap_err();
        assert!(
            error.contains(&format!("unexpected hybrid APK entry {name}")),
            "{error}"
        );
    }
}

#[test]
fn seeded_no_library_can_name_a_file_of_the_host() {
    for own in [
        "assets/app.plan",
        "assets/App.PLAN",
        "assets/exactkeep.json",
        "assets/delivery.json",
        "assets/app_assets/photo.png",
        "assets/App_Assets/photo.png",
        "assets/app_assets",
        "assets/world.shaders",
        "assets/world.Assets",
    ] {
        assert!(is_host_asset(own), "{own}");
    }
    assert!(!is_host_asset("assets/map/app.plan"));
}

#[test]
fn seeded_an_apk_holds_exactly_the_assets_of_its_libraries() {
    use crate::hybrid_verify::{verify_hybrid_with, HybridExpectation, HybridVerifyOptions};
    use crate::hybrid_verify_tests::{minimal_dex, minimal_plan_bytes, MockTools};

    let expected = HybridExpectation {
        manifest: None,
        package: "com.exact.hello".into(),
        world: None,
        min_sdk: 29,
        allow_cleartext: false,
    };
    let page = "assets/sign.html";
    let files = serde_json::json!({ page: format!("{:x}", sha2::Sha256::digest(b"page")) });
    let keep = serde_json::to_vec(&serde_json::json!(["digest", [], [], files])).unwrap();
    let verify = |assets: &[(&str, &[u8], u16)]| {
        let dex = minimal_dex("Lexact/android/ExactActivity;");
        let library = crate::tests::elf(crate::PAGE);
        let mut entries: Vec<(&str, &[u8], u16)> = vec![
            ("AndroidManifest.xml", b"manifest", 0),
            ("resources.arsc", b"res", 0),
            ("classes.dex", &dex, 0),
            ("assets/app.plan", minimal_plan_bytes(), 0),
            ("assets/ExactKeep.json", &keep, 0),
            ("lib/arm64-v8a/libexact_android.so", &library, 0),
        ];
        entries.extend_from_slice(assets);
        verify_hybrid_with(
            &crate::tests::zip(&entries, true, None),
            &HybridVerifyOptions::default(),
            &expected,
            &MockTools::plain("com.exact.hello", false),
        )
        .unwrap_err()
    };
    // The files are right, compressed or not. This APK only lacks the modules that brought them.
    for method in [0, 8] {
        let error = verify(&[(page, b"page", method)]);
        assert!(
            error.contains("ExactKeep.json without Android providers"),
            "{error}"
        );
    }
    assert!(verify(&[]).contains("assets/sign.html is missing"));
    for (name, data) in [(page, b"other"), ("assets/other", b"other")] {
        let error = verify(&[(name, data, 0)]);
        assert!(
            error.contains(&format!("unexpected hybrid APK entry {name}")),
            "{error}"
        );
    }
}
