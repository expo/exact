use super::{check, check_stage, is_host_asset};
use sha2::Digest;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn seeded_library_assets_match_the_receipt() {
    let digest = |data: &[u8]| format!("{:x}", sha2::Sha256::digest(data));
    let receipt = |files: serde_json::Value| {
        serde_json::to_vec(&serde_json::json!(["digest", [], [], files])).unwrap()
    };
    let (map, sign) = ("assets/map/style.json", "assets/sign.html");
    let native = ("librender.so", digest(b"code"));
    let both = receipt(serde_json::json!({
        map: digest(b"style"), sign: digest(b"page"), native.0: native.1
    }));
    let style = (map, digest(b"style"));
    let page = (sign, digest(b"page"));
    check(&BTreeMap::new(), None).unwrap();
    check(&BTreeMap::from([style.clone(), page.clone()]), Some(&both)).unwrap();
    for (found, receipt, want) in [
        (
            vec![page.clone()],
            None,
            "unexpected hybrid APK entry assets/sign.html",
        ),
        (
            vec![style.clone()],
            Some(&both),
            "assets/sign.html is missing",
        ),
        (
            vec![style.clone(), (sign, digest(b"other"))],
            Some(&both),
            "unexpected hybrid APK entry assets/sign.html",
        ),
    ] {
        let error = check(&found.into_iter().collect(), receipt.map(Vec::as_slice)).unwrap_err();
        assert!(error.contains(want), "{error}");
    }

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
    fs::write(assets.join("sign.html"), "other").unwrap();
    let error = check_stage(stage.path(), Some(&both)).unwrap_err();
    assert!(error.contains("assets/sign.html"), "{error}");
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
        "assets/world.shaders",
        "assets/world.Assets",
    ] {
        assert!(is_host_asset(own), "{own}");
    }
    assert!(!is_host_asset("assets/map/app.plan"));
}
