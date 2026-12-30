//! Files that a host opens and pictures that it saves: hosts and grants.

use super::*;

#[test]
fn show_file_checks_hosts_and_read_grants() {
    let source = r#"component App:
  action show:
    showFile(PATH)
  view:
    button "Show" press=show
"#;
    let check = |host: &str, path: &str, grants: &str| {
        let app = r#"{"app":{"id":"org.example.plan","name":"Plan"},"modules":["app-sources"],"grants":[GRANTS]}"#;
        let app = app.replace("GRANTS", grants);
        let source = source.replace("PATH", path);
        // This form of the app's web module needs no TypeScript tools.
        let module = "export const implementation = () => ({shareFiles: paths => paths.map(path => new File([], path))});";
        let files: Files = &[
            ("app.contract", source.as_bytes()),
            ("app.json", app.as_bytes()),
            ("modules/web/index.mjs", module.as_bytes()),
        ];
        run(&format!("exact check {host}"), files).0
    };
    let granted = r#""fs.read app:/data""#;
    let plan = r#""app:/data/plan.pdf", title="Plan.pdf""#;
    for host in ["android", "web", "ios", "macos", "windows"] {
        let out = check(host, plan, granted);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
    }
    for host in ["android", "macos", "ios", "windows"] {
        for (path, grants) in [
            (r#""app:/cache/plan.pdf""#, granted),
            (r#""app:/data/../plan.pdf""#, granted),
            (plan, ""),
        ] {
            let out = check(host, path, grants);
            assert_eq!(
                finding_sites(
                    &out,
                    if matches!(host, "ios" | "windows") {
                        "[command.showFile]"
                    } else {
                        "command.showFile"
                    }
                ),
                [("app.contract", 3)],
                "{host}: {:?}",
                out.findings
            );
        }
    }
    let collection = r#"type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)
component App:
  action show:
    showFile("app:/data/plan.pdf", title="Plan.pdf")
  view:
    column:
      button "Show" press=show
      list virtualized=true height=384 estimated-item-height=48:
        for note in notes:
          text note.title
"#;
    let files: Files = &[
        ("app.contract", collection.as_bytes()),
        (
            "app.json",
            br#"{"app":{"id":"org.example.plan","name":"Plan"},"grants":["fs.read app:/data"]}"#,
        ),
    ];
    for host in ["ios", "macos"] {
        let out = run(&format!("exact check {host}"), files).0;
        assert_ne!(out.exit_code, 0, "{host}");
        assert_eq!(
            finding_sites(&out, "command.showFile"),
            [("app.contract", 6)],
            "{host}: {:?}",
            out.findings
        );
        assert!(out
            .findings
            .iter()
            .any(|f| f.message.contains("standalone") && f.message.contains("web link")));
    }
    let world = source.replace("PATH", plan).replace(
        "    button",
        "    column:\n      canvas surface=world() width=40 height=20\n      button",
    );
    let files: Files = &[
        ("app.contract", world.as_bytes()),
        ("app.json", br#"{"app":{"id":"org.example.plan","name":"Plan"},"worlds":{"world":"chronobounce"},"grants":["fs.read app:/data"]}"#),
    ];
    for host in ["ios", "macos"] {
        let out = run(&format!("exact check {host}"), files).0;
        assert_eq!(
            finding_sites(&out, "command.showFile"),
            [("app.contract", 3)],
            "{host}: {:?}",
            out.findings
        );
    }
    let out = check("linux", plan, granted);
    let said = format!("{:?}", out.findings);
    assert_ne!(out.exit_code, 0);
    assert!(
        said.contains("showFile") && said.contains("show a `link` to the web address"),
        "{said}"
    );
}

#[test]
fn a_picture_of_a_canvas_needs_a_drawer_and_a_grant() {
    let source = r#"component App:
  state shot = ""
  action save:
    captureScreenshot("ink", "app:/tmp/picture.png")
  action saved(e: FrameCapture):
    shot = e.path
  view:
    column:
      canvas id="ink" capture=saved width=200 height=100
      button "Save" press=save
      text shot
"#;
    let check = |host: &str, grants: &str| {
        let app = r#"{"app":{"id":"org.example.ink","name":"Ink"},"grants":[GRANTS]}"#;
        let app = app.replace("GRANTS", grants);
        let files: Files = &[
            ("app.contract", source.as_bytes()),
            ("app.json", app.as_bytes()),
        ];
        run(&format!("exact check {host}"), files).0
    };
    let granted = r#""fs.write app:/tmp""#;
    let out = check("android", granted);
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    let out = check("android", "");
    let key = "command.captureScreenshot";
    assert_eq!(finding_sites(&out, key), [("app.contract", 4)]);
    for host in ["ios", "macos", "windows"] {
        let drawn = source.replace("canvas id", "canvas surface=board(marks=1) id");
        let app = r#"{"app":{"id":"org.example.ink","name":"Ink"},"surfaces":{"board":"ink::Board"},"grants":["fs.write app:/tmp"]}"#;
        let surface = |source: &str| {
            run(
                &format!("exact check {host}"),
                &[
                    ("app.contract", source.as_bytes()),
                    ("app.json", app.as_bytes()),
                ],
            )
            .0
        };
        let out = surface(&drawn);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
        if host == "windows" {
            let mixed = drawn
                .replace(
                    "canvas surface",
                    "canvas id=\"ink\" width=10 height=10\n      canvas surface",
                )
                .replace("marks=1) id=\"ink\"", "marks=1)");
            let refusal = surface(&mixed);
            let grants = app.replace(
                "fs.write app:/tmp",
                r#"fs.write app:/data/picture.png","fs.write screenshots:/"#,
            );
            let file = drawn.replace("app:/tmp/", "app:/data/");
            let both = run(
                "exact check windows",
                &[
                    ("app.contract", file.as_bytes()),
                    ("app.json", grants.as_bytes()),
                ],
            )
            .0;
            assert_eq!(both.exit_code, 0, "{:?}", both.findings);
            assert!(
                refusal
                    .findings
                    .iter()
                    .any(|f| f.message.contains("Windows") && f.message.contains("surfaces")),
                "{:?}",
                refusal.findings
            );
            let denied = surface(&drawn.replace("app:/tmp/", "app:/data/"));
            assert!(
                denied
                    .findings
                    .iter()
                    .any(|f| f.message.contains("fs.write app:/data")),
                "{:?}",
                denied.findings
            );
            continue;
        }
        let collection = format!(
            r#"type Clip = {{ id: string, sort: number }}
collection clips: Clip key id origin:
  order (sort desc)

{drawn}      list virtualized=true height=160 estimated-item-height=40:
        for c in clips:
          row height=40:
            text c.id
"#
        );
        let out = surface(&collection);
        assert_eq!(finding_sites(&out, key), [("app.contract", 8)], "{host}");
        assert!(out
            .findings
            .iter()
            .any(|f| f.message.contains("standalone")));
        let outside = drawn.replace("app:/tmp/", "app:/data/");
        let out = surface(&outside);
        assert_eq!(finding_sites(&out, key), [("app.contract", 4)]);
        assert!(out
            .findings
            .iter()
            .any(|f| f.message.contains("fs.write app:/data")));
        let out = check(host, granted);
        assert!(
            out.findings
                .iter()
                .any(|f| f.message.contains("captureScreenshot") && f.message.contains("surfaces")),
            "{host}: {:?}",
            out.findings
        );
    }
    for (host, says) in [
        (
            "web",
            "the web does not run captureScreenshot. Call `toBlob`",
        ),
        (
            "linux",
            "Keep `captureScreenshot` and `capture` in an entry for Android",
        ),
        (
            "windows",
            "Windows does not run the command `captureScreenshot`",
        ),
    ] {
        let out = check(host, granted);
        assert_eq!(out.exit_code, 1, "{host}");
        let said = out.findings.iter().any(|f| f.message.contains(says));
        assert!(said, "{host}: {:?}", out.findings);
    }
}
