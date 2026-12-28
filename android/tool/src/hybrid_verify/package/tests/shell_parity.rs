//! Input on Windows takes the sources of `build.sh`.
use super::*;

const FIELDS: &str = r#"component App:
  state draft = ""
  state sent = ""
  state turns = 0
  action edit(next: string):
    draft = next
  action send:
    sent = draft
  action turn:
    turns = turns + 1
  view:
    column padding=24 gap=24:
      textarea value=draft input=edit field-sizing="content" aria-label="Note" width=280
      input value=draft input=edit submit=send field-sizing="content" -exact-text-axis="vertical" aria-label="Name" width=280
      text `Sent: ${sent}` testId="sent"
      button "Turn" press=turn rotate="30deg" translate="40px 60px" scale=1.5 testId="turn"
      column scale=1.5 transform-origin="0 0":
        text `Turns: ${turns}` testId="turns"
"#;

const TURNED: &str = r#"component App:
  state turns = 0
  action turn:
    turns = turns + 1
  view:
    column:
      button "Turn" press=turn rotate="30deg"
"#;

fn write(app: &Path, source: &str) {
    write_contract(app, source);
    let json = r#"{"app":{"id":"com.exact.parity","name":"Parity"}}"#;
    fs::write(app.join("app.json"), json).unwrap();
}

fn features(app: &Path, source: &str) -> Features {
    write(app, source);
    let plan = android::compile(app, None, true).unwrap_or_else(|e| panic!("{e}\n{source}"));
    Features::for_plan(&plan)
}

/// The files that `host-sources.sh` picks for a development host with these features alone.
#[cfg(unix)]
fn shell_sources(root: &Path, features: &[&str]) -> std::collections::BTreeSet<PathBuf> {
    let script = include_str!("../../../../../hybrid/host-sources.sh");
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-euc", &format!("{script}\nprintf '%s\\n' \"$@\"")])
        .envs(["drawn", "profile"].map(|name| (name, "")))
        .env("nv_stage", "/nowhere")
        .env("stage", "/stage")
        .env("root", crate::workspace().unwrap())
        .env("host_dir", root);
    for name in script.split('$').skip(1) {
        let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        let name = &name[..end.unwrap_or(name.len())];
        let paths = ["drawn", "profile", "nv_stage", "stage", "root", "host_dir"];
        if !name.is_empty() && !paths.contains(&name) {
            shell.env(name, if features.contains(&name) { "1" } else { "0" });
        }
    }
    let output = shell.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let files = String::from_utf8(output.stdout).unwrap();
    files.lines().map(PathBuf::from).collect()
}

#[cfg(unix)]
#[test]
fn each_app_has_the_kotlin_of_the_shell_build() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let root = crate::workspace().unwrap().join(android::KOTLIN);
    // `plan-features.sh` answers most variables from the plan. `build.sh` sets these others.
    for (source, selected) in [(FIELDS, &["has_inputs", "has_keyboard"][..]), (TURNED, &[])] {
        let built = features(app, source).kotlin_sources(&root, app).unwrap();
        let built: std::collections::BTreeSet<_> = (built.iter())
            .map(|path| match path.strip_prefix(app) {
                Ok(generated) => Path::new("/stage").join(generated),
                Err(_) => path.clone(),
            })
            .collect();
        let mut selected = selected.to_vec();
        let plan = android::compile(app, None, true).unwrap();
        selected.extend(crate::needs_child_order(&plan).then_some("child_order"));
        let table = include_str!("../../../../../hybrid/plan-features.sh");
        let rows = table
            .split_whitespace()
            .filter_map(|row| row.split_once(":--"));
        selected.extend(rows.filter_map(|(name, query)| {
            exact_core_link::command::answer(&plan, &format!("--{query}"))?.then_some(name)
        }));
        let expected = shell_sources(&root, &selected);
        assert_eq!(built, expected, "{source}");
    }
}

#[test]
fn a_turned_control_alone_links_the_transforms() {
    let dir = tempfile::tempdir().unwrap();
    for (source, turned) in [
        (TURNED.replace(" rotate=\"30deg\"", ""), false),
        (FIELDS.into(), true),
    ] {
        let features = features(dir.path(), &source);
        assert_eq!(
            features.link_flags.contains(&"--cfg=exact_transforms"),
            turned
        );
    }
}

#[test]
fn an_input_app_keeps_the_other_refusals() {
    let dir = tempfile::tempdir().unwrap();
    for source in [
        FIELDS.replace("submit=send", "change=edit"),
        FIELDS.replace(
            "rotate=\"30deg\"",
            "rotate=(turns > 0 ? \"30deg\" : \"0deg\")",
        ),
    ] {
        write(dir.path(), &source);
        let error = android::compile(dir.path(), None, true).unwrap_err();
        assert!(error.contains("host-pack"), "{error}\n{source}");
    }
}

fn package_app(source: &str, export: &str) -> Vec<u8> {
    let dir = checkout_build_dir();
    write(dir.path(), source);
    let apk = package_source(dir.path());
    export_apk(&apk, export);
    fs::read(apk).unwrap()
}

#[test]
#[ignore = "requires Android SDK, JDK, Kotlin, pinned Android Rust target and offline Cargo dependencies"]
fn source_build_packages_fields_from_checkout() {
    package_app(FIELDS, "EXACT_ANDROID_FIELDS_APK");
}
