use super::*;

#[test]
fn seeded_alternate_icons_keep_their_names_in_the_catalog_and_plist() {
    use serde_json::json;
    let app = TempDir::new().unwrap();
    let pack = TempDir::new().unwrap();
    make_app(app.path());
    make_host_pack(pack.path(), SdkTarget::Device);
    let path = app.path().join("app.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let icon = |name: &str, color| {
        let src = format!("{name}.png");
        let file = fs::File::create(app.path().join(&src)).unwrap();
        let mut encoder = png::Encoder::new(file, 1024, 1024);
        encoder.set_compression(png::Compression::Fastest);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![color; 3 * 1024 * 1024])
            .unwrap();
        json!([{"src":src,"sizes":"1024x1024","type":"image/png"}])
    };
    manifest["icons"] = icon("primary", 0);
    manifest["alternate_icons"] = json!([{"name":"Alt","icons":icon("alt", 255)}]);
    fs::write(&path, manifest.to_string()).unwrap();
    let run = |args: &[&str]| {
        Command::new(exact_bin())
            .current_dir(app.path())
            .args(args)
            .arg("--json")
            .output()
            .unwrap()
    };
    let checked = run(&["check", "ios"]);
    assert!(checked.status.success(), "{checked:?}");
    let built = run(&[
        "build",
        "ios",
        "--unsigned",
        "--host-pack",
        pack.path().to_str().unwrap(),
    ]);
    assert!(built.status.success(), "{built:?}");
    let result: serde_json::Value = serde_json::from_slice(&built.stdout).unwrap();
    let bundle = Path::new(result["result"]["bundle"].as_str().unwrap());
    let plist = fs::read_to_string(bundle.join("Info.plist")).unwrap();
    assert!(
        plist.contains("CFBundleAlternateIcons") && plist.contains("<key>Alt</key>"),
        "{plist}"
    );
    let car = Command::new("xcrun")
        .args(["assetutil", "--info"])
        .arg(bundle.join("Assets.car"))
        .output()
        .unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&car.stdout).unwrap();
    for name in ["AppIcon", "Alt"] {
        assert!(rows.iter().any(|row| row["Name"] == name));
    }
    let alt = manifest["alternate_icons"][0].clone();
    for name in ["../Escape", "appIcon", "alt"] {
        manifest["alternate_icons"] = json!([alt, {"name":name,"icons":manifest["icons"]}]);
        fs::write(&path, manifest.to_string()).unwrap();
        let bad = run(&["check", "ios"]);
        assert_eq!(bad.status.code(), Some(1), "{bad:?}");
        assert!(String::from_utf8_lossy(&bad.stdout).contains("alternate_icons"));
    }
}
