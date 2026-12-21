use super::*;
use crate::{build_unmeasured, regressions_tests::fixture};
use std::fs;

#[test]
fn a_recognizer_edit_gets_a_new_wasm_target() -> std::io::Result<()> {
    use std::{ffi::OsStr, fs};

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    for package in ["web/motion", "motion", "color", "num"] {
        fs::create_dir_all(root.join(package).join("src"))?;
        fs::write(root.join(package).join("Cargo.toml"), "")?;
    }
    for file in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        fs::write(root.join(file), "")?;
    }
    fs::create_dir(root.join("motion/src/gesture"))?;
    let file = root.join("motion/src/gesture/runtime.rs");
    fs::write(&file, "old")?;
    let (first, _) = motion_build(root, root)?;
    fs::write(&file, "new")?;
    let (second, cargo) = motion_build(root, root)?;
    assert_ne!(second, first);
    let env: BTreeMap<_, _> = cargo.get_envs().collect();
    for key in ["CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"] {
        assert_eq!(env[OsStr::new(key)], Some(second.as_os_str()), "{key}");
    }
    fs::write(file, "old")?;
    assert_eq!(motion_build(root, root)?.0, first);
    fs::write(root.join("rust-toolchain.toml"), "new pin")?;
    assert_ne!(motion_build(root, root)?.0, first);
    Ok(())
}

fn publish(name: &str, motion: bool) -> String {
    let temp = tempfile::tempdir().unwrap();
    let output = temp.path().join(name);
    let result = crate::build_unmeasured(&crate::Build {
        app: Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../apps")
            .join(name),
        out: output.clone(),
        development: false,
        fragment: None,
    });
    let verdict = result.verdict;
    assert_eq!(verdict, exact_op::Verdict::Pass, "{:?}", result.findings);
    for asset in ["motion.wasm", "exact-motion.mjs"] {
        let path = output.join(asset);
        assert_eq!(path.exists(), motion, "{asset}");
        assert!(!motion || path.is_file(), "{asset}");
    }
    std::fs::read_to_string(output.join("index.html")).unwrap()
}

#[test]
fn hello_emits_zero_motion_assets_or_script() {
    assert!(!publish("hello", false).contains("exact-motion.mjs"));
}

#[test]
fn apple_gestures_builds_on_static_web_with_motion_runtime() {
    let html = publish("apple-gestures", true);
    assert!(html.contains("/exact-motion.mjs"), "{html}");
    for gesture in [
        "swipe(both, knee=64, commit=110, resistance=0.2)",
        "detents(translate, -220, -110, 0, resistance=0.2, scroll=handoff)",
    ] {
        assert!(html.contains(gesture), "{html}");
    }
    assert!(
        html.contains("data-reorderfor") || html.contains("single-list"),
        "{html}"
    );
}

const EXIT: &str = "-exact-exit-animation";
const LAYOUT: &str = "-exact-layout-transition";

fn compare_pages(name: &str, value: &str, counts: (usize, usize)) {
    let live = r#"component App:
  state shown = true
  action toggle:
    shown = !shown
  view:
    column:
      button "Toggle" press=toggle
      if shown:
        text "First" height=32@exit
      text "Row" height=32@layout"#;
    let literal = "component App:\n  view:\n    text \"Row\" height=32";
    let publish = |body: &str, expected: Option<(usize, usize)>| {
        let source = format!("keyframes leave:\n  to opacity=0\n{body}\n");
        let (_dir, mut request) = fixture(&source);
        request.development = false;
        let page = crate::prepare(&request).unwrap();
        let check = crate::check_source(&request.app.join("app.contract"), &source);
        for findings in [check, page.warnings] {
            if let Some((exits, layouts)) = expected {
                assert_eq!(findings.len(), 1, "{findings:?}");
                let note = &findings[0];
                assert_eq!(note.id, "web.motion-ignored");
                assert!(
                    note.message.contains(&format!("{exits} {EXIT}")),
                    "{note:?}"
                );
                assert!(
                    note.message.contains(&format!("{layouts} {LAYOUT}")),
                    "{note:?}"
                );
            } else {
                assert!(findings.is_empty(), "{findings:?}");
            }
        }
        page.files
    };
    let plain = publish(literal, None);
    let commented =
        format!("{literal}\n    // {name}={value:?}\n    /- text \"Off\" {name}={value:?}");
    assert!(plain == publish(&commented, None));
    assert!(plain == publish(&format!("{literal} {name}={value:?}"), Some(counts)));

    let row = |declaration: &str| {
        live.replace("@exit", if name == EXIT { declaration } else { "" })
            .replace("@layout", if name == LAYOUT { declaration } else { "" })
    };
    let bound = format!(r#" {name}=(shown ? "{value}" : "none")"#);
    assert!(publish(&row(""), None) == publish(&row(&bound), Some(counts)));
}

#[test]
fn ignored_motion_exit_leaves_static_and_interactive_pages_unchanged() {
    compare_pages(EXIT, "leave 2s", (1, 0));
}

#[test]
fn ignored_motion_layout_leaves_static_and_interactive_pages_unchanged() {
    compare_pages(LAYOUT, "2s ease", (0, 1));
}

#[test]
fn ignored_motion_counts_declarations_in_the_checked_sources() {
    let source = r#"use Row from "./row.contract"
type Media = { prefersReducedMotion: bool }
fn motion(media: Media, glide: string) -> string = media.prefersReducedMotion ? "none" : glide
component App:
  resource media = exactViewport() as shape Media
  state shown = true
  derive glide = shown ? "1s ease" : "none"
  action toggle:
    shown = !shown
  view:
    column:
      button "Toggle" press=toggle
      if shown:
        text "First" -exact-layout-transition=motion(media, glide)
      Row(on=shown)
      Row(on=shown)
"#;
    let row = r#"keyframes leave:
  to opacity=0
style Slide:
  -exact-layout-transition="1s ease"
component Row(on: bool):
  view:
    column class=Slide:
      // -exact-exit-animation="leave 1s"
      /- text "Disabled" -exact-layout-transition="2s linear"
      text "-exact-layout-transition=" -exact-exit-animation=(on ? "leave 2s" : "none")
      text "Row" -exact-layout-transition=(on ? "300ms ease" : "none")
"#;
    let (_dir, mut request) = fixture(source);
    request.development = false;
    fs::write(request.app.join("row.contract"), row).unwrap();
    let check = crate::check_source(&request.app.join("app.contract"), source);
    let result = build_unmeasured(&request);
    assert_eq!(result.exit_code, 0, "{:?}", result.findings);
    for findings in [check, result.findings] {
        assert_eq!(findings.len(), 1, "{findings:?}");
        let note = &findings[0];
        assert_eq!(note.id, "web.motion-ignored");
        assert_eq!(note.severity, exact_diag::Severity::Warning);
        for words in [
            "1 -exact-exit-animation",
            "3 -exact-layout-transition",
            "do not play on the web yet",
            "layout changes are immediate",
        ] {
            assert!(note.message.contains(words), "{note:?}");
        }
    }
}

fn refuses_motion(source: &str, name: &str) {
    let (_dir, mut request) = fixture(source);
    request.development = false;
    let check = crate::check_source(&request.app.join("app.contract"), source);
    let result = build_unmeasured(&request);
    assert_eq!(result.exit_code, 1, "{source} {:?}", result.findings);
    assert!(!request.out.exists());
    for findings in [check, result.findings] {
        let error = &findings[0];
        assert_eq!(error.severity, exact_diag::Severity::Error);
        assert!(error.message.contains(name), "{error:?}");
    }
}

fn rejects_invalid_motion(name: &str, bad: &str) {
    let constant = format!(
        r#"keyframes leave:
  to opacity=0
component App:
  view:
    text "Row" {name}="{bad}" + ""
"#
    );
    refuses_motion(&constant, name);
    for value in [
        format!(r#"(shown ? "none" : "{bad}")"#),
        "effect".into(),
        "motion(shown, effect)".into(),
        format!(r#"motion(shown, "{bad}")"#),
    ] {
        let source = format!(
            r#"keyframes leave:
  to opacity=0
fn motion(on: bool, value: string) -> string = on ? value : "none"
component App:
  state shown = true
  state effect = "none"
  action toggle:
    shown = !shown
    effect = "{bad}"
  view:
    column:
      button "Toggle" press=toggle
      if shown:
        text "Row" {name}={value}
"#
        );
        refuses_motion(&source, name);
    }
}

#[test]
fn ignored_motion_rejects_missing_exit_keyframes() {
    refuses_motion(
        r#"component App:
  view:
    text "Row" -exact-exit-animation="absent " + "1s"
"#,
        EXIT,
    );
}

#[test]
fn ignored_motion_rejects_endless_exits() {
    rejects_invalid_motion(EXIT, "leave 1s infinite");
}

#[test]
fn ignored_motion_rejects_invalid_layout_timing() {
    rejects_invalid_motion(LAYOUT, "bogus");
}
