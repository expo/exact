//! Executables inside `Contents/Helpers`, signed with their app.
use super::*;
use serde_json::{json, Value};

fn mail_app(mut macos: Value) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let mail = workspace_root().join("host/macos/tests/mail");
    for name in ["app.contract", "store.rs"] {
        fs::copy(mail.join(name), tmp.path().join(name)).unwrap();
    }
    macos["store"] = true.into();
    let manifest = json!({"app":{"name":"Mail","id":"test.mail"}, "host":{"macos": macos}});
    fs::write(tmp.path().join("app.json"), manifest.to_string()).unwrap();
    tmp
}

fn verify_installed(path: &Path) -> Result<Vec<u8>, String> {
    let flags = ["--verify", "--deep", "--strict", "--all-architectures"];
    checked(bin("codesign").args(flags).arg(path))
}

pub(super) fn check_image_install(dmg: &Path, check: impl FnOnce(&Path)) {
    let name = dmg.with_extension("app");
    let name = name.file_name().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let volume = &dir.path().join("volume");
    fs::create_dir(volume).unwrap();
    let app = volume.join(name);
    let copy = dir.path().join(name);
    let attach = [
        "attach",
        "-readonly",
        "-nobrowse",
        "-noautoopen",
        "-mountpoint",
    ];
    checked(bin("hdiutil").args(attach).arg(volume).arg(dmg)).unwrap();
    let link = fs::read_link(volume.join("Applications"));
    let mounted = verify_installed(&app);
    let copied = checked(bin("ditto").arg(&app).arg(&copy));
    checked(bin("hdiutil").arg("detach").arg(volume)).unwrap();

    assert_eq!(link.unwrap(), Path::new("/Applications"));
    mounted.unwrap();
    copied.unwrap();
    verify_installed(&copy).unwrap();
    check(&copy);
}

#[test]
#[ignore = "builds a direct release with a nested arm64 executable on macOS"]
fn seeded_macos_release_seals_the_declared_helper() {
    let temp = mail_app(json!({"resources":[{"from":"tool","to":"Helpers/speech"}]}));
    let app = temp.path();
    fs::write(app.join("tool.c"), "int main(void) { return 42; }").unwrap();
    let args = [
        "clang",
        "-target",
        "arm64-apple-macos14.0",
        "tool.c",
        "-o",
        "tool",
    ];
    checked(bin("xcrun").current_dir(app).args(args)).unwrap();
    let options = release_in(app.join("out"));
    let product = build_app(app, &options).unwrap();
    let helper = product.bundle.join("Contents/Helpers/speech");
    verify_installed(&helper).unwrap();
    verify_installed(&product.bundle).unwrap();
    assert_eq!(Command::new(&helper).status().unwrap().code(), Some(42));
    fs::write(app.join("tool"), "broken").unwrap();
    assert!(build_app(app, &options).is_err());
    verify_installed(&product.bundle).unwrap();
    fs::remove_file(helper).unwrap();
    let why = exact_macos::package::package_dmg(&product, app, None).unwrap_err();
    assert!(why.contains("verify signature"), "{why}");
}

#[test]
#[ignore = "builds a release app and re-signs its unsigned copy for a disk image"]
fn mcp_relay_is_signed_inside_the_release_and_disk_image() {
    let temp = mail_app(json!({"mcpRelay":true}));
    let app = temp.path();
    let mut options = release_in(workspace_root().join("target/macos-mcp"));
    options.signing_identity = Some("-".into());
    let mut product = build_app(app, &options).unwrap();
    let helper = product.bundle.join("Contents/Helpers/exact-mcp");
    assert!(product.hardened_runtime && helper.is_file());
    let archive = product.dsym_archive.as_ref().unwrap();
    let dsym = checked(bin("unzip").arg("-Z1").arg(archive)).unwrap();
    let files = String::from_utf8(dsym).unwrap();
    assert!(files.contains("DWARF/exact-mcp"), "{files}");
    let unsigned = app.join("Mail.app");
    checked(bin("ditto").arg(&product.bundle).arg(&unsigned)).unwrap();
    product.bundle = unsigned;
    let helper = product.bundle.join("Contents/Helpers/exact-mcp");
    for path in [&product.bundle, &helper] {
        checked(bin("codesign").arg("--remove-signature").arg(path)).unwrap();
    }
    product.signed = false;
    product.hardened_runtime = false;
    let pkg = exact_macos::package::package_dmg(&product, app, Some("-")).unwrap();
    check_image_install(&pkg.dmg, |copy| {
        verify_installed(&copy.join("Contents/Helpers/exact-mcp")).unwrap();
    });
}
