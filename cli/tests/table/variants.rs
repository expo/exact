//! A development build of an app beside the released one (`variants` in app.json).

#[cfg(target_os = "linux")]
use crate::mobile::{common::Fixture, linux_bootstrap};
use crate::{run, Files};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCE: &[u8] = b"api notes:
  url \"{env:API_URL}\"
  source first() -> string:
    get \"/first\"
component App:
  state draft = \"\" persist
  resource note = notes.first() else empty()
  view:
    text note
";

const HOSTS: [&str; 5] = ["ios", "macos", "android", "linux", "web"];

fn manifest() -> Vec<u8> {
    json!({
        "app": { "id": "org.example.notes", "name": "Notes" },
        "name": "Notes",
        "id": "org.example.notes",
        "start_url": "/",
        "icons": [{ "src": "assets/icon.svg", "type": "image/svg+xml" }],
        "env": ["API_URL"],
        "protocol_handlers": [{ "protocol": "notes", "url": "/?u=%s" }],
        "variants": {
            "dev": {
                "idSuffix": ".dev",
                "name": "Notes Dev",
                "env": { "API_URL": "https://staging.example/v1" }
            }
        }
    })
    .to_string()
    .into_bytes()
}

const ICON: &[u8] =
    b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><path d=\"M0 0h8v8z\"/></svg>";

/// `exact` as a person starts it, which a call of [`run`] cannot show: the process chooses the
/// variant before it does anything else.
fn exact(app: &Path, args: &[&str]) -> (bool, Value) {
    exact_with("", app, args)
}

/// [`exact`] with `variant` in the environment and an empty standard input.
fn exact_with(variant: &str, app: &Path, args: &[&str]) -> (bool, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_exact"))
        .args(args)
        .arg("--json")
        .current_dir(app)
        .env("EXACT_VARIANT", variant)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let json = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{args:?}: {e}: {text}"));
    (out.status.success(), json)
}

/// What each host's builder reads from the app in `EXACT_TEST_APP`.
#[test]
#[ignore = "runs in a process of its own, started by the next test"]
fn identities() {
    let app = std::env::var_os("EXACT_TEST_APP").unwrap();
    let app = Path::new(&app);
    let source = app.join("app.contract");
    let plan = |host| match contract::compile_path_ported_for_target(&source, host).unwrap() {
        contract::PortCompiled::Ordinary(plan, _) => plan,
        _ => panic!("a collection"),
    };
    let mac = exact_macos::MacosAppConfig::load(app).unwrap();
    let manifest = contract::Manifest::read(app).unwrap();
    let ios = exact_apple_stamp::plist::declared_bundle_id(&manifest);
    let linux = exact_linux_api::describe(app, &plan("linux"), false).unwrap();
    let grants = |host| format!("{:?}", plan(host)).contains("https://staging.example/v1/first");
    let read = json!({
        "macos": [mac.bundle_id, mac.name, mac.url_schemes],
        "ios": [ios, manifest.name],
        "android": [exact_android_tool::app_package(app).unwrap(), manifest.name],
        // `exact/apps/<id>` below the data folder of the person is the folder of the app.
        "linux": [linux.id, linux.name],
        "plans": HOSTS.map(|host| plan(host).app_id),
        "staging": HOSTS.map(grants),
        "output": contract::for_variant("macos"),
        "updates": (["org.example.notes", "org.example.notes.dev"]
            .map(|domain| contract::check_delivery_domain(app, domain).is_ok())),
    });
    println!("identities {read}");
}

#[test]
fn a_variant_is_another_app_on_every_host() {
    // The domain of an update stream is `app.id`, whatever the stores call the app.
    let mut app: Value = serde_json::from_slice(&manifest()).unwrap();
    app["host"] = json!({
        "ios": { "bundleId": "org.example.notes-ios" },
        "android": { "applicationId": "org.example.notes_android" }
    });
    let app = app.to_string();
    let files: Files = &[
        ("app.contract", SOURCE),
        ("app.json", app.as_bytes()),
        (".env", b"API_URL=https://notes.example/v1"),
        ("assets/icon.svg", ICON),
    ];
    let (_, dir) = run("exact version", files);
    let read = |variant: &str| -> Value {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "variants::identities",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env("EXACT_TEST_APP", &dir.0)
            .env("EXACT_VARIANT", variant)
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let at = text.find("identities {");
        let at = at.unwrap_or_else(|| panic!("{text}{}", String::from_utf8_lossy(&out.stderr)));
        let line = text[at..].lines().next().unwrap();
        serde_json::from_str(&line["identities ".len()..]).unwrap()
    };
    let expected = |id: &str, name: &str, scheme: &str, staging: bool, output: &str| {
        json!({
            "macos": [id, name, [scheme]],
            "ios": [id.replace("notes", "notes-ios"), name],
            "android": [id.replace("notes", "notes_android"), name],
            "linux": [id, name],
            "plans": (vec![id; HOSTS.len()]),
            "staging": (vec![staging; HOSTS.len()]),
            "output": output,
            "updates": [!staging, true],
        })
    };
    assert_eq!(
        read(""),
        expected("org.example.notes", "Notes", "notes", false, "macos")
    );
    assert_eq!(
        read("dev"),
        expected(
            "org.example.notes.dev",
            "Notes Dev",
            "notes.dev",
            true,
            "macos-dev"
        )
    );
}

#[test]
fn both_builds_of_a_page_stand_beside_each_other() {
    let files: Files = &[
        ("app.contract", SOURCE),
        ("app.json", &manifest()),
        (".env", b"API_URL=https://notes.example/v1"),
        ("assets/icon.svg", ICON),
    ];
    let (_, dir) = run("exact version", files);
    let built = |args: &[&str]| {
        let (passed, out) = exact(&dir.0, args);
        assert!(passed, "{out}");
        PathBuf::from(out["result"]["bundle"].as_str().unwrap())
    };
    let identity = |bundle: &Path| {
        let assets = std::fs::read_dir(bundle.join("assets")).unwrap();
        let mut files = assets.map(|entry| entry.unwrap().path());
        let page = files.find(|path| path.extension().is_some_and(|e| e == "webmanifest"));
        let page: Value = serde_json::from_slice(&std::fs::read(page.unwrap()).unwrap()).unwrap();
        (page["id"].clone(), page["name"].clone())
    };
    let dev = built(&["build", "web", "--variant", "dev"]);
    let app = built(&["build", "web"]);
    // The second build leaves the first in place.
    assert_eq!(
        identity(&dev),
        (json!("org.example.notes.dev"), json!("Notes Dev"))
    );
    assert_eq!(identity(&app), (json!("org.example.notes"), json!("Notes")));

    let before = files_of(&app);
    let mut json: Value = serde_json::from_slice(&manifest()).unwrap();
    json.as_object_mut().unwrap().remove("variants");
    std::fs::write(dir.0.join("app.json"), json.to_string()).unwrap();
    assert!(
        before == files_of(&built(&["build", "web"])),
        "the key changed the released app"
    );
}

/// What a build contains. `provenance.json` is a receipt with a digest of the sources.
fn files_of(bundle: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![bundle.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if !path.ends_with("provenance.json") {
                files.insert(path.clone(), std::fs::read(path).unwrap());
            }
        }
    }
    files
}

#[test]
fn a_variant_that_no_one_declared_starts_nothing() {
    let plain: Files = &[
        (
            "app.contract",
            b"component App:\n  view:\n    text \"Hi\"\n",
        ),
        (
            "app.json",
            br#"{"app":{"id":"org.example.notes","name":"Notes"}}"#,
        ),
    ];
    let (_, dir) = run("exact version", plain);
    for verb in [
        &["build", "web"][..],
        &["dev", "web", "--once"],
        &["check", "app.contract"],
    ] {
        let (passed, out) = exact(&dir.0, &[verb, &["--variant", "dev"]].concat());
        assert!(!passed, "{verb:?}");
        let refusal = &out["findings"][0]["message"];
        assert_eq!(refusal, "app.json declares no variant `dev`", "{verb:?}");
    }
    assert!(!dir.0.join(".exact").exists());
}

#[test]
fn the_environment_chooses_a_variant_only_for_commands_about_an_app() {
    let page: &[u8] = b"component App:\n  view:\n    text \"Hi\"\n";
    let files: Files = &[
        ("plain/app.contract", page),
        (
            "plain/app.json",
            br#"{"app":{"id":"org.example.notes","name":"Notes"}}"#,
        ),
        ("lone/app.contract", page),
        ("app/app.contract", page),
        ("app/app.json", &manifest()),
    ];
    let (_, dir) = run("exact version", files);
    // These verbs have no `--variant`, and `verify` has no host.
    for args in [&["push"][..], &["verify"], &["open", "/"]] {
        let (passed, out) = exact_with("dev", &dir.0.join("plain"), args);
        let refusal = &out["findings"][0]["message"];
        assert!(!passed, "{args:?}");
        assert_eq!(refusal, "app.json declares no variant `dev`", "{args:?}");
    }
    let (_, out) = exact_with("dev", &dir.0, &["test", "plain"]);
    let refusal = &out["findings"][0]["message"];
    assert_eq!(refusal, "app.json declares no variant `dev`");
    let lone = dir.0.join("lone");
    for args in [
        &["check", "--grammar-textmate"][..],
        &["check", "--grammar-treesitter"],
        &["check", "app.contract"],
    ] {
        let (passed, out) = exact_with("dev", &lone, args);
        assert!(passed, "{args:?}: {out}");
    }
    let (passed, out) = exact_with("dev", &lone, &["build", "web"]);
    assert!(!passed, "{out}");
    // Here the word is the text to type.
    let (_, out) = exact(&lone, &["type", "field", "--text", "--variant"]);
    assert_eq!(out["verb"], "type");
    // An editor checks its buffer from the folder above the app.
    let buffer = ["check", "--stdin", "--stdin-as", "app/app.contract"];
    let (_, out) = exact(&dir.0, &[&buffer[..], &["--variant", "dev"]].concat());
    assert!(!out.to_string().contains("declares no variant"), "{out}");
}

#[test]
fn a_windows_build_of_a_variant_has_a_folder_of_its_own() {
    let files: Files = &[
        (
            "app.contract",
            b"component App:\n  view:\n    text \"Hi\"\n",
        ),
        ("app.json", &manifest()),
        ("assets/icon.svg", ICON),
    ];
    let (_, dir) = run("exact version", files);
    let program = |args: &[&str]| {
        let (passed, out) = exact(&dir.0, &[&["build", "windows", "--plan"], args].concat());
        assert!(passed, "{out}");
        let path = PathBuf::from(out["result"]["product_path"].as_str().unwrap());
        path.strip_prefix(&dir.0).unwrap().to_owned()
    };
    let folder = Path::new("target/exact-windows");
    assert_eq!(program(&[]), folder.join("build/Notes/Notes.exe"));
    assert_eq!(
        program(&["--variant", "dev"]),
        folder.join("build-dev/Notes Dev/Notes Dev.exe")
    );
}

#[test]
fn a_store_package_keeps_the_identity_of_its_approved_input() {
    let (_, dir) = run("exact version", &[("app.json", &manifest())]);
    let digest = "a".repeat(64);
    let approved = ["--store-input", "input", "--expect", &digest];
    let build = ["build", "ios", "--release", "--profile", "app-store"];
    let export = ["--from-export", "export", "--eas", "eas.json"];
    for args in [
        [&build[..], &approved].concat(),
        [&["release", "ios"], &approved[..]].concat(),
        [&["release", "android", "--expect", &digest], &export[..]].concat(),
    ] {
        let refused = |variant| {
            let (passed, out) = exact_with(variant, &dir.0, &args);
            assert!(!passed, "{args:?}");
            let message = out["findings"][0]["message"].as_str().unwrap();
            message.contains("identity of its approved input")
        };
        assert!(refused("dev"), "{args:?}");
        assert!(!refused(""), "{args:?}");
    }
}

/// Each build takes updates from a stream of its own, so that neither installs one of the other.
#[cfg(target_os = "linux")]
#[test]
fn a_variant_refuses_the_update_stream_of_the_app() {
    let stream = |domain: &str| {
        let mut signed = Fixture::new();
        signed.root.domain = domain.into();
        linux_bootstrap(&mut signed).to_string()
    };
    let app = json!({
        "app": { "id": "test.app", "name": "Example" },
        "host": { "linux": { "updates": { "mode": "nextLaunch" } } },
        "variants": { "dev": { "idSuffix": ".dev", "name": "Example Dev" } }
    })
    .to_string();
    let plan = |variant: &[&str], streams: Files| {
        let mut files: Vec<(&str, &[u8])> = vec![
            (
                "app.contract",
                b"component App:\n  view:\n    text \"Hi\"\n",
            ),
            ("app.json", app.as_bytes()),
        ];
        files.extend(streams);
        let (_, dir) = run("exact version", &files);
        let line = [&["build", "linux", "--release", "--plan"], variant].concat();
        let (passed, out) = exact(&dir.0, &line);
        (
            passed,
            out["result"]["host"]["updates"]["domain"].clone(),
            out,
        )
    };
    let (base, own) = (stream("test.app"), stream("test.app.dev"));
    let (base, own) = (base.as_bytes(), own.as_bytes());
    let dev = &["--variant", "dev"][..];

    let (passed, domain, out) = plan(&[], &[("delivery.json", base)]);
    assert!(passed && domain == "test.app", "{out}");
    let (passed, domain, out) = plan(dev, &[("delivery.json", base), ("delivery.dev.json", own)]);
    assert!(passed && domain == "test.app.dev", "{out}");
    let (passed, _, out) = plan(dev, &[("delivery.json", base), ("delivery.dev.json", base)]);
    assert!(
        !passed && out.to_string().contains("test.app.dev, the id"),
        "{out}"
    );
    // A variant without a stream of its own takes no updates.
    let (passed, domain, out) = plan(dev, &[("delivery.json", base)]);
    assert!(passed && domain.is_null(), "{out}");
}
