use super::*;

fn app(manifest: Value, files: &[&str]) -> (tempfile::TempDir, contract::Manifest) {
    let app = tempfile::tempdir().unwrap();
    for name in files {
        let path = app.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let manifest = contract::Manifest {
        json: manifest,
        ..Default::default()
    };
    (app, manifest)
}

fn own() -> Value {
    json!({"host": {"ios": {"widgetBundle": "ios/Widgets"}}})
}

#[test]
fn the_folder_holds_the_extension() {
    let (app, manifest) = app(
        own(),
        &[
            "ios/Widgets/Views/Streak.swift",
            "ios/Widgets/Bundle.swift",
            "ios/Widgets/Info.plist",
            "ios/Widgets/Widgets.entitlements",
            "ios/Widgets/.DS_Store",
            "ios/Widgets/Assets.xcassets/Contents.json",
            "ios/Widgets/de.lproj/Localizable.strings",
            "ios/Widgets/Data/words.json",
            "ios/Other.swift",
        ],
    );
    let folder = app.path().join("ios/Widgets");
    let paths = |names: &[&str]| names.iter().map(|name| folder.join(name)).collect();
    let expected = Files {
        swift: paths(&["Bundle.swift", "Views/Streak.swift"]),
        catalogs: paths(&["Assets.xcassets"]),
        copied: paths(&["Data/words.json", "de.lproj"]),
    };
    assert_eq!(files(app.path(), &manifest).unwrap(), Some(expected));
    let none = contract::Manifest::default();
    assert_eq!(files(app.path(), &none).unwrap(), None);
}

#[test]
fn a_bundle_that_cannot_be_built_is_refused_with_its_edit() {
    let swift = "ios/Widgets/Bundle.swift";
    let with = |key: &str| {
        let mut manifest = own();
        manifest[key] = json!([{"kind": "card"}]);
        manifest
    };
    let outside = json!({"host": {"ios": {"widgetBundle": "../Widgets"}}});
    for (manifest, files, said) in [
        (own(), &[][..], "holds no Swift file"),
        (own(), &["ios/Widgets/words.json"], "holds no Swift file"),
        (own(), &[swift, "ios/Widgets/a.metal"], "does not compile"),
        (with("widgets"), &[swift], "Move the widgets into"),
        (with("controls"), &[swift], "Move the controls into"),
        (outside, &[swift], "../Widgets"),
    ] {
        let (app, manifest) = app(manifest, files);
        let error = check(app.path(), &manifest).unwrap_err().to_string();
        assert!(error.contains(said), "{error}");
    }
}
