use super::*;

#[test]
fn seeded_an_export_gives_the_path_of_a_source_and_how_to_make_it() {
    let read = |text: &str| {
        let export = export(text, "app_data").ok()?;
        Some((export.source, export.stateful, export.drawing))
    };
    let made = |ty: &str, value: &str| read(&format!("exact_logic_abi::export!({ty}, {value});"));
    let feeds = "app_data::feeds::Feeds";
    let unit = Some(("feeds::Feeds".to_owned(), false, false));
    let state = Some(("feeds::Feeds".to_owned(), true, false));
    assert_eq!(made(feeds, feeds), unit);
    assert_eq!(made(feeds, "app_data::feeds::Feeds::default()"), state);
    assert_eq!(made(feeds, "Default::default()"), state);
    for other in [
        "app_data::Feeds",
        "app_data::Feeds::default()",
        "app_data::feeds::Feeds::new()",
        "app_data::feeds::Feeds::default(1)",
        "{ app_data::feeds::Feeds::default() }",
    ] {
        assert_eq!(made(feeds, other), None, "{other}");
    }
    assert_eq!(made("app_data", "app_data"), None);
    assert_eq!(made("other::Feeds", "other::Feeds"), None);
    let both = |drawn: &str| {
        read(&format!(
            "exact_logic_abi::export!({feeds}, Default::default()); exact_logic_abi::export_draw!({drawn});"
        ))
    };
    assert_eq!(both(feeds), Some(("feeds::Feeds".into(), true, true)));
    assert_eq!(both("app_data::Other"), None);
}

/// An app in a workspace, whose SDK is absent.
fn app(file: impl Fn(&str, &str)) {
    file(
        "Cargo.toml",
        "[workspace]\nmembers = [\"app/data\"]\n[workspace.dependencies]\nexact-data-seam = { path = \"sdk/data/seam\" }\ncurve = \"1\"\n",
    );
    file(
        "app/logic/Cargo.toml",
        "[package]\nname = \"app-logic\"\n[lib]\ncrate-type = [\"cdylib\"]\n[dependencies]\napp-data = { path = \"../data\" }\nexact-logic-abi = { path = \"../../sdk/logic/abi\" }\n",
    );
    file(
        "app/logic/src/lib.rs",
        "exact_logic_abi::export!(app_data::Feeds, app_data::Feeds);",
    );
    file("app/data/src/lib.rs", "");
    file("app/data/Cargo.toml", PLAIN);
}

const PLAIN: &str = "[package]\nname = \"app-data\"\n[dependencies]\nexact-data-seam = { path = \"../../sdk/data/seam\" }\n";

#[test]
fn seeded_only_a_data_crate_with_inputs_of_its_own_brings_a_lock() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    let file = |path: &str, text: &str| {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    app(file);
    let read = || {
        let input = selection(&root, "app-logic")?;
        Ok::<_, String>((input.supply, lock(&root, &input)?))
    };
    // The lock that `cargo test` leaves decides nothing here.
    file("Cargo.lock", "version = 4\n");
    assert_eq!(read().unwrap(), (Supply::Sdk, None));
    let sha256 = exact_delivery::encode_hex(Sha256::digest("version = 4\n").into());
    let pinned = Some(api::live::Lock {
        file: "../Cargo.lock".into(),
        sha256,
    });
    let own = (Supply::SdkAndApp, pinned);

    let shared = "exact-data-seam.workspace = true\n";
    let inherited = PLAIN.replace(
        "exact-data-seam = { path = \"../../sdk/data/seam\" }\n",
        shared,
    );
    for text in [
        inherited.clone(),
        format!("{inherited}curve.workspace = true\n"),
        format!("{PLAIN}[dev-dependencies]\ncurve = \"1\"\n"),
    ] {
        file("app/data/Cargo.toml", &text);
        assert_eq!(read().unwrap(), own, "{text}");
    }
    file("app/data/Cargo.toml", PLAIN);
    for extra in ["app/data/build.rs", ".cargo/config.toml"] {
        file(extra, "");
        assert_eq!(read().unwrap(), own, "{extra}");
        fs::remove_file(dir.path().join(extra)).unwrap();
    }
    assert_eq!(read().unwrap().0, Supply::Sdk);

    for (text, reason) in [
        (PLAIN.replace("../../sdk/", "../../other/"), "one Rust SDK"),
        (PLAIN.replace("exact-data-seam", "seam"), "exact-data-seam"),
        (
            format!("{PLAIN}[package.metadata.exact]\ndata-source = \"Other\"\n"),
            "data-source",
        ),
    ] {
        file("app/data/Cargo.toml", &text);
        let refused = read().unwrap_err();
        assert!(refused.contains(reason), "{refused}");
    }
}
