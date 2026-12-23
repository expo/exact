use super::*;
use serde_json::{json, Value};
use std::os::unix::fs::{symlink, PermissionsExt};

fn declare(app: &Path, rows: Value) -> Result<Resources, String> {
    let manifest = json!({"host": {"macos": {"resources": rows}}});
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    plan(app)
}

fn mapping(to: &str) -> Value {
    json!({"from": "runtime", "to": to})
}

#[test]
fn only_declared_resources_ship_with_their_layout_and_execute_bits() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    let contents = app.join("Contents");
    let unused = plan(app).unwrap();
    assert!(unused.is_empty());
    assert_eq!(unused.helper(), None);
    unused.stage(&contents).unwrap();
    assert!(!contents.exists());

    fs::create_dir_all(app.join("runtime/nested/empty")).unwrap();
    let tool = app.join("runtime/nested/tool");
    fs::write(&tool, b"run").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o751)).unwrap();
    fs::write(app.join("readme"), b"help").unwrap();
    fs::create_dir_all(contents.join("Resources")).unwrap();
    let rows =
        json!([mapping("Resources/data/example"), {"from":"readme", "to":"Resources/data/help"}]);
    let resources = declare(app, rows).unwrap();
    assert!(!resources.is_empty());
    resources.stage(&contents).unwrap();
    let data = contents.join("Resources/data");
    assert!(data.join("example/nested/empty").is_dir());
    let copy = data.join("example/nested/tool");
    assert_eq!(fs::read(&copy).unwrap(), b"run");
    assert_eq!(
        fs::metadata(&copy).unwrap().permissions().mode() & 0o111,
        0o111
    );
    assert_eq!(fs::read(data.join("help")).unwrap(), b"help");
    assert!(resources.stage(&contents).is_err());
}

#[test]
fn refuses_ambiguous_paths_generated_names_and_overlapping_destinations() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    fs::write(app.join("runtime"), b"data").unwrap();
    for rows in [
        json!(null),
        json!({}),
        json!([{"from":"runtime"}]),
        json!([{"from":"runtime", "to":"Resources/a", "extra":true}]),
        json!([{"from":"../runtime", "to":"Resources/a"}]),
        json!([{"from":app.join("runtime"), "to":"Resources/a"}]),
        json!([{"from":"./runtime", "to":"Resources/a"}]),
    ] {
        assert!(declare(app, rows.clone()).is_err(), "{rows}");
    }
    for to in [
        "",
        "Resources",
        "MacOS/main",
        "/Resources/a",
        "Resources/a//b",
        "Resources/../Info.plist",
        "Resources/./a",
        "Resources/a\\b",
        "Resources/a:b",
        "Resources/plan.BIN",
        "Resources/ORIGIN.plan/x",
        "Resources/assets/x",
        "Resources/WebViews/a",
        "Resources/delivery-assets.json",
        "Resources/app.ibc",
        "Resources/en.lproj/plan.bin",
        "Resources/trailing.",
        "Resources/ leading",
        "Resources/inner/..",
        "Resources/foo\u{0}",
    ] {
        assert!(declare(app, json!([mapping(to)])).is_err(), "{to:?}");
    }
    for (a, b) in [
        ("a", "a"),
        ("a", "A/b"),
        ("a/b", "a"),
        ("Straße", "STRASSE"),
        ("Café", "cafe\u{301}"),
        ("A/one", "a/two"),
    ] {
        let rows = json!([
            mapping(&format!("Resources/{a}")),
            mapping(&format!("Resources/{b}"))
        ]);
        assert!(declare(app, rows).is_err(), "{a} and {b}");
    }
}

#[test]
fn refuses_links_secrets_special_files_and_recursive_output() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    let source = app.join("runtime");
    fs::create_dir(&source).unwrap();
    symlink(&source, app.join("alias")).unwrap();
    fs::write(source.join("file"), b"x").unwrap();
    assert!(declare(app, json!([{"from":"alias/file","to":"Resources/demo"}])).is_err());
    let rows = json!([mapping("Resources/demo")]);
    let resources = declare(app, rows).unwrap();
    assert!(resources.check_output(&app.join("alias/new/out")).is_err());
    if app.join("RUNTIME").is_dir() {
        assert!(resources.check_output(&app.join("RUNTIME/out")).is_err());
    }
    assert!(resources.check_output(&app.join("build")).is_ok());
    assert!(resources.stage(&source).is_err());
    for name in [
        ".env.local",
        "credentials.json",
        "secrets.slot0.json",
        "private.p8",
    ] {
        let secret = source.join(name);
        fs::write(&secret, b"").unwrap();
        assert!(plan(app).is_err(), "{name}");
        fs::remove_file(secret).unwrap();
    }
    let link = source.join("link");
    fs::hard_link(app.join("app.json"), &link).unwrap();
    assert!(plan(app).is_err());
    fs::remove_file(&link).unwrap();
    let socket = std::os::unix::net::UnixListener::bind(&link).unwrap();
    assert!(plan(app).is_err());
    drop(socket);
    fs::remove_file(&link).unwrap();
    symlink(app, &link).unwrap();
    assert!(plan(app).is_err());
}

#[test]
fn staging_refuses_source_substitution_and_existing_destinations() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    let output = app.join("Contents/Resources");
    fs::create_dir_all(&output).unwrap();
    let contents = output.parent().unwrap();
    let file = app.join("runtime");
    fs::write(&file, b"file").unwrap();
    let resources = declare(app, json!([mapping("Resources/demo")])).unwrap();
    let destination = output.join("demo");
    let alias = output.join("STRASSE");
    fs::write(&alias, b"preserve").unwrap();
    let other = declare(app, json!([mapping("Resources/Straße")])).unwrap();
    assert!(other.stage(contents).is_err());
    assert_eq!(fs::read(&alias).unwrap(), b"preserve");
    fs::write(&destination, b"keep").unwrap();
    assert!(resources.stage(contents).is_err());
    assert_eq!(fs::read(&destination).unwrap(), b"keep");
    fs::remove_file(&destination).unwrap();
    symlink(app, &destination).unwrap();
    let nested = declare(app, json!([mapping("Resources/demo/escape")])).unwrap();
    assert!(nested.stage(contents).is_err());
    assert!(!app.join("escape").exists());
    fs::remove_file(&destination).unwrap();
    fs::write(&file, b"changed").unwrap();
    assert!(resources.stage(contents).is_err());
    assert!(!destination.exists());
    fs::remove_file(&file).unwrap();
    symlink(app.join("app.json"), &file).unwrap();
    assert!(resources.stage(contents).is_err());
    assert!(!destination.exists());
}

fn executable() -> Vec<u8> {
    // A thin arm64 MH_EXECUTE with a macOS build version, entry point and system library.
    let mut words = vec![0xfeed_facfu32, 0x0100_000c, 0, 2, 3, 104, 0, 0];
    words.extend([0x32, 24, 1, 14 << 16, 0, 0]);
    words.extend([0x8000_0028, 24, 136, 0, 0, 0]);
    words.extend([0x0c, 56, 24, 0, 0, 0]);
    let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.extend_from_slice(b"/usr/lib/libSystem.B.dylib\0");
    bytes.resize(140, 0);
    bytes
}

#[test]
fn seeded_macos_helper_is_one_executable_beside_ordinary_resources() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("Resources")).unwrap();
    let file = app.join("runtime");
    let bytes = executable();
    fs::write(&file, &bytes).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(app.join("notes"), "data").unwrap();
    let helper = mapping("Helpers/speech-tool");
    let rows = json!([helper, {"from":"notes","to":"Resources/speech-tool"}]);
    let bundle = declare(app, rows.clone()).unwrap();
    assert_eq!(bundle.helper(), Some(Path::new("Helpers/speech-tool")));
    bundle.stage(&contents).unwrap();
    let copy = contents.join("Helpers/speech-tool");
    assert_eq!(fs::read(&copy).unwrap(), bytes);
    assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o755);
    assert_eq!(
        fs::read(contents.join("Resources/speech-tool")).unwrap(),
        b"data"
    );
    assert!(bundle.stage(&contents).is_err());
    for to in [
        "Helpers/",
        "Helpers/a/b",
        "Helpers/..",
        "Helpers/../MacOS/tool",
        "Helpers/.hidden",
    ] {
        assert!(declare(app, json!([mapping(to)])).is_err(), "{to}");
    }
    assert!(declare(app, json!([helper, mapping("Helpers/second")])).is_err());
    let other = app.join("Other");
    fs::create_dir_all(other.join("Resources")).unwrap();
    fs::write(&file, "changed").unwrap();
    assert!(bundle.stage(&other).is_err());
    assert!(!other.join("Helpers/speech-tool").exists());
    assert_eq!(fs::read(copy).unwrap(), bytes);
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(declare(app, rows).is_err());
}

#[test]
fn seeded_macos_helper_refuses_incompatible_code() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    let file = app.join("runtime");
    let bytes = executable();
    fs::write(&file, &bytes).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    let rows = json!([mapping("Helpers/tool")]);
    assert!(declare(app, rows.clone()).is_err());
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    declare(app, rows).unwrap();
    for (offset, value) in [
        (0, 0),
        (4, 7),
        (12, 6),
        (20, 105),
        (40, 2),
        (46, 15),
        (56, 0),
        (88, 255),
        (104, b'@'),
    ] {
        let mut bad = bytes.clone();
        bad[offset] = value;
        fs::write(&file, bad).unwrap();
        let err = plan(app).err().expect("bad helper admitted");
        assert!(
            err.contains("host.macos.resources[0].from"),
            "{offset}: {err}"
        );
    }
}
