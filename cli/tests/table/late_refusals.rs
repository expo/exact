//! Mistakes that a build or the running app refuses. `exact check` names each at its source.
use super::{finding, run};

const APP: &str =
    r#"{"app": {"id": "org.example.late", "name": "Late"}, "grants": ["fs.write app:/tmp"]}"#;

/// The findings of an app, each with its file, its line and its text.
fn findings(host: &str, source: &str, app: &str) -> Vec<(String, Option<usize>, String)> {
    let files = [("app.contract", source), ("app.json", app)];
    let files = files.map(|(name, text)| (name, text.as_bytes()));
    let (out, _) = run(&format!("exact check {host}"), &files);
    let place = |d: &exact_diag::Diagnostic| {
        let range = d.range.as_ref();
        let file = range.map_or(String::new(), |r| r.file.clone());
        (file, range.map(|r| r.line), d.message.clone())
    };
    let errors = (out.findings.iter()).filter(|d| d.severity == exact_diag::Severity::Error);
    errors.map(place).collect()
}

fn page(element: &str) -> String {
    format!("component App:\n  view:\n    column:\n      {element}\n")
}

fn capture(path: &str) -> String {
    format!(
        r#"component App:
  state shot = ""
  action save:
    captureScreenshot("ink", "{path}")
  action saved(e: FrameCapture):
    shot = e.path
  view:
    column:
      canvas id="ink" capture=saved width=200 height=100
      button "Save" press=save
      text shot
"#
    )
}

fn partition(name: &str) -> String {
    format!(
        r#"component App:
  state on = false
  state name = "persist:work"
  action next(value: string):
    name = value
    on = !on
  view:
    column:
      input aria-label="Name" value=name change=next
      iframe id="page" src="https://example.com/" partition={name} height=200
"#
    )
}

#[test]
fn each_late_refusal_has_a_finding_at_its_line() {
    let picture = r#"image "assets/gone.png" alt="Gone" width=20 height=20"#;
    let grid = |rows: &str| {
        format!("view display=\"grid\" grid-template-{rows}=\"repeat(4097, 1px)\":\n        text \"One\"")
    };
    let film = r#"video src="assets/gone.mp4" poster="assets/gone.png" aria-label="Film""#;
    let choice = r#"image ("ab".includes("a") ? "assets/gone.png" : "assets/lost.png") alt="Gone""#;
    let cases = [
        ("android", capture("app:/tmp/a%20b.png"), 4, "without `%`"),
        ("android", capture(r"app:/tmp/a\\b.png"), 4, "without `%`"),
        ("ios", page(&grid("columns")), 4, "at most 4,096 tracks"),
        ("macos", page(&grid("rows")), 4, "at most 4,096 tracks"),
        ("android", page(&grid("columns")), 4, "at most 4,096 tracks"),
        (
            "android",
            partition(r#"(on ? "persist:a b" : name)"#),
            10,
            "A name has 1 to 64",
        ),
        (
            "android",
            partition(r#"(on ? "" : `persist:${name}`)"#),
            10,
            "A name has 1 to 64",
        ),
        ("ios", page(picture), 4, "no file `assets/gone.png`"),
        ("macos", page(picture), 4, "no file `assets/gone.png`"),
        ("android", page(picture), 4, "no file `assets/gone.png`"),
        ("ios", page(choice), 4, "no file `assets/lost.png`"),
        ("macos", page(film), 4, "no file `assets/gone.mp4`"),
        ("android", page(film), 4, "no file `assets/gone.png`"),
    ];
    for (host, source, line, said) in cases {
        let all = findings(host, &source, APP);
        let place = ("app.contract", Some(line));
        let named = |(file, line, text): &(String, Option<usize>, String)| {
            (file.as_str(), *line) == place && text.contains(said)
        };
        assert!(all.iter().any(named), "{host} {source}: {all:?}");
    }
}

#[test]
fn a_character_that_a_property_list_cannot_hold_has_its_line_in_the_manifest() {
    let cases = [
        (r#""app": {"id": "org.example.late", "name":"#, "0001", "}"),
        (r#""app": {"id": "org.example.late", "name":"#, "FFFF", "}"),
        (r#""short_name":"#, "001F", ""),
        (r#""start_url":"#, "FFFE", ""),
        (r#""shortcuts": [{"url": "/", "name":"#, "0001", "}]"),
        (r#""host": {"ios": {"localNetworking":"#, "0008", "}}"),
    ];
    for (key, character, close) in cases {
        let app = match key.starts_with(r#""app""#) {
            true => "",
            false => r#""app": {"id": "org.example.late", "name": "Late"},"#,
        };
        let app = format!("{{\n  {app}\n  {key} \"/\\u{character}\"{close}\n}}\n");
        for host in ["ios", "android", "web"] {
            let all = findings(host, &page("text \"One\""), &app);
            let named = |(file, line, text): &(String, Option<usize>, String)| {
                (file.as_str(), *line) == ("app.json", Some(3))
                    && text.contains(&format!("Remove U+{character}"))
            };
            assert!(all.iter().any(named), "{host} {app}: {all:?}");
        }
    }
}

#[test]
fn what_the_hosts_take_has_no_finding() {
    let grid =
        "view display=\"grid\" grid-template-columns=\"repeat(4096, 1px)\":\n        text \"One\"";
    let shown = r#"image "app:/data/later.png" alt="Later""#;
    for (host, source) in [
        ("android", capture("app:/tmp/a b.png")),
        ("ios", page(grid)),
        ("android", page(grid)),
        ("android", partition("name")),
        ("android", partition(r#"(on ? "persist:work" : name)"#)),
        ("ios", page(shown)),
        ("android", page(shown)),
    ] {
        let all = findings(host, &source, APP);
        assert!(all.is_empty(), "{host} {source}: {all:?}");
    }
}

/// A build for a native host turns the colour into hex, which its linker takes.
#[test]
fn a_native_build_links_a_role_with_a_wide_colour() {
    let source = page(r#"text "One" color="AccentColor""#);
    let design =
        "forma late\n\ntheme\n  AccentColor = light-dark(oklch(0.5 0.2 250), oklch(0.7 0.2 250))\n";
    let files: super::Files = &[
        ("app.contract", source.as_bytes()),
        ("app.json", APP.as_bytes()),
        ("app.forma", design.as_bytes()),
    ];
    let (out, dir) = run("exact check android", files);
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    assert!(finding(&out, "theme.contextual").is_none());
    let entry = dir.0.join("app.contract");
    let compiled = contract::compile_path_ported_for_target(&entry, "android");
    let Ok(contract::PortCompiled::Ordinary(plan, _)) = compiled else {
        panic!("the app has no collection");
    };
    exact_core_link::emit_android(&plan).unwrap();
}
