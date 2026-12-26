//! Apps that a guide shows in full. The guide holds the only copy of their code.
use super::*;

/// Write the files under `heading` of `guide`, each named on its code fence, and add a launch
/// part that uses the app as a person would.
fn app(guide: &str, heading: &str, check: &str) -> tempfile::TempDir {
    let text = fs::read_to_string(workspace_root().join(guide)).unwrap();
    let start = format!("\n{heading}\n");
    assert_eq!(text.matches(&start).count(), 1, "{guide} {heading}");
    let level = heading.split(' ').next().unwrap().len();
    let app = tempfile::tempdir().unwrap();
    let mut file: Option<(PathBuf, String)> = None;
    for line in text.split_once(&start).unwrap().1.lines() {
        if let Some((_, body)) = &mut file {
            if line != "```" {
                *body += line;
                body.push('\n');
                continue;
            }
            let (path, body) = file.take().unwrap();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        } else if let Some(fence) = line.strip_prefix("```") {
            let name = fence
                .split_once(' ')
                .expect("a fence without a file name")
                .1;
            file = Some((app.path().join(name), String::new()));
        } else if line.starts_with('#') && line.split(' ').next().unwrap().len() <= level {
            break;
        }
    }
    let launch = app.path().join("modules/check/apple/launch");
    fs::create_dir_all(&launch).unwrap();
    fs::write(launch.join("Check.swift"), check).unwrap();
    edit(app.path(), |manifest| {
        manifest["launch"] = serde_json::json!(["check"]);
    });
    app
}

fn edit(app: &Path, change: impl FnOnce(&mut serde_json::Value)) {
    let path = app.join("app.json");
    let mut manifest = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut manifest);
    fs::write(path, manifest.to_string()).unwrap();
}

fn run(app: &Path, out: &str, args: &[&str], folder: Option<&Path>) {
    let out = workspace_root().join("target/macos-guides").join(out);
    let executable = build_app(app, &release_in(out)).unwrap().executable;
    let home = tempfile::tempdir().unwrap();
    let status = run_probe_command(
        &executable,
        Command::new(&executable)
            .args(args)
            .envs(folder.map(|path| ("EXPORTS", path)))
            .env("CFFIXED_USER_HOME", home.path().canonicalize().unwrap()),
    );
    assert!(status.success(), "{status}");
}

#[test]
#[ignore = "opens folder panels in an AppKit window and writes files"]
fn exported_files_keep_what_a_folder_has() {
    let app = app(
        "docs/site/pages/platforms/macos.md",
        "## Export several files",
        include_str!("Export.swift"),
    );
    let stick = export::Stick::insert();
    run(app.path(), "export", &[], Some(&stick.volume()));
}

#[test]
#[ignore = "opens AppKit windows and a SwiftUI Settings window"]
fn one_settings_scene_serves_every_window() {
    let app = app(
        "modules/AUTHORING.md",
        "### Open a SwiftUI Settings scene on macOS",
        include_str!("Settings.swift"),
    );
    run(app.path(), "settings", &[], None);

    // A document that opens the app starts the session after AppKit finished launching.
    let contract = app.path().join("app.contract");
    let text = fs::read_to_string(&contract).unwrap();
    let (head, view) = text.split_once("  view:\n").unwrap();
    let head = head.replace("component App:\n", "component App:\n  state wide = 200\n");
    let source: String = view.lines().map(|l| format!("    {l}\n")).collect();
    let panes = include_str!("panes.contract").replace("SOURCE\n", &source);
    fs::write(contract, head + &panes).unwrap();
    edit(app.path(), |manifest| {
        manifest["host"]["macos"]["workspace"] = serde_json::json!({
            "panes": ["source", "items", "detail"], "dividers": ["first", "second"],
            "documentField": "body", "documentTitle": "title", "rows": "rows"
        });
    });
    let note = app.path().join("Note.txt");
    fs::write(&note, "A note").unwrap();
    let args = ["-NSOpen", note.to_str().unwrap()];
    run(app.path(), "settings-document", &args, None);
}
