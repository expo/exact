use super::{finding, finding_sites, run, Files};

#[test]
fn android_check_locates_rotation_outside_the_canvas_presenter() {
    let source = br#"component App:
  view:
    column:
      text "Turn" rotate="45deg"
      text "Reverse" rotate="0 0 -1 30deg"
      text "Tilt" rotate="x 30deg"
      input aria-label="Name" rotate="45deg"
"#;
    let (out, _) = run("exact check android", &[("app.contract", source)]);
    for key in ["style.rotate", "style.rotate_axis"] {
        assert!(finding(&out, key).is_none(), "{:?}", out.findings);
    }
    for key in ["value.style.rotate", "value.style.rotate_axis"] {
        assert_eq!(
            finding_sites(&out, key),
            [("app.contract", 6), ("app.contract", 7)]
        );
        let hint = finding(&out, key).unwrap().expected.as_deref().unwrap();
        assert!(
            hint.contains("z axis") && hint.contains("no children"),
            "{hint}"
        );
    }
}

#[test]
fn android_motion_requires_a_leaf_after_mounting() {
    let source = br#"component App:
  state shown = true
  view:
    column:
      view rotate="30deg" -exact-layout-transition="200ms ease"
      view rotate="30deg" -exact-layout-transition="200ms ease":
        if shown:
          input aria-label="Conditional field"
      view rotate="30deg" -exact-layout-transition="200ms ease":
        for label in ["Repeated field"] key=label:
          input aria-label=label
      view rotate="30deg" -exact-layout-transition="200ms ease":
        Editor()
      Shell():
        if shown:
          input aria-label="Slotted field"
      view rotate="0deg" -exact-layout-transition="none":
        Editor()
component Shell:
  slot
  view:
    view rotate="30deg" -exact-layout-transition="200ms ease":
      children
component Editor:
  view:
    input aria-label="Component field"
"#;
    let (out, _) = run("exact check android", &[("app.contract", source)]);
    for key in [
        "value.style.rotate",
        "value.style.rotate_axis",
        "value.style.layout_transition",
    ] {
        assert_eq!(
            finding_sites(&out, key),
            [6, 9, 12, 22].map(|line| ("app.contract", line)),
            "{key}"
        );
    }
}

#[test]
fn android_check_admits_dialog_detents_and_refuses_non_dialog_targets() {
    let valid = br#"component App:
  state compact = false
  view:
    column:
      dialog id="sheet" closedby="any" navigationDetent=(compact ? "240" : "medium large") navigationGrabber=(compact ? "visible" : "auto"):
        text "Sheet"
"#;
    let (ok, _) = run(
        "exact check android app.contract",
        &[("app.contract", valid)],
    );
    assert_eq!(ok.exit_code, 0, "{:?}", ok.findings);

    let non_dialog = br#"component App:
  view:
    column navigationDetent="medium large" navigationGrabber="hidden":
      text "Not a dialog"
"#;
    let (bad, _) = run(
        "exact check android app.contract",
        &[("app.contract", non_dialog)],
    );
    assert_ne!(bad.exit_code, 0, "{:?}", bad.findings);
    for key in ["prop.navigationDetent", "prop.navigationGrabber"] {
        assert!(
            finding(&bad, key).is_some(),
            "missing {key}: {:?}",
            bad.findings
        );
    }
}

#[test]
fn hostless_tests_run_actions_on_an_ios_card() {
    let files: Files = &[
        (
            "app.contract",
            br##"component App:
  state status = "Ready"
  state x = 0
  action drag(dx: number, dy: number):
    x = x + dx
  action cancel:
    x = 0
  action copy:
    copyText(status)
    status = "Copied"
  view:
    column -exact-layout-transition="300ms ease":
      box width=80 height=40 pan=drag pancancel=cancel rotate="10deg" background-image="linear-gradient(#112233, #445566)"
      text status user-select="text" testId="status"
      button "Copy" press=copy testId="copy"
"##,
        ),
        (
            "app.json",
            br#"{"app":{"id":"org.example.card","name":"Card"},"grants":["clipboard.write"]}"#,
        ),
        (
            "app.test.contract",
            br#"test "copy the label":
  expect text "status" == "Ready"
  tap "copy"
  expect text "status" == "Copied"
"#,
        ),
    ];
    let without_grant = [files[0], files[2]];
    let (ungranted, _) = run("exact test app.test.contract", &without_grant);
    assert_ne!(ungranted.exit_code, 0);
    assert!(
        ungranted
            .findings
            .iter()
            .any(|f| f.message.contains("clipboard.write")),
        "{ungranted:?}"
    );
    let (checked, _) = run("exact check ios app.contract", files);
    assert_eq!(checked.exit_code, 0, "{:?}", checked.findings);
    let (out, _) = run("exact test app.test.contract", files);
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    assert!(out.result["tests"][0]["checkpoint"].is_string());
}

#[test]
fn hostless_test_refuses_an_unsupported_native_style() {
    let files: Files = &[
        (
            "app.contract",
            br#"component App:
  view:
    box filter="brightness(2)" width=40 height=40:
      text "Ready" testId="status"
"#,
        ),
        (
            "app.test.contract",
            br#"test "read the label":
  expect text "status" == "Ready"
"#,
        ),
    ];
    for line in [
        "exact check ios app.contract",
        "exact test app.test.contract",
    ] {
        let (out, _) = run(line, files);
        assert!(out.exit_code != 0, "{line}: {out:?}");
        assert!(
            out.findings.iter().any(|f| f.message.contains("filter")
                || f.actual.as_deref().is_some_and(|a| a.contains("filter"))),
            "{line}: {out:?}"
        );
    }
}

#[test]
fn standalone_copy_uses_the_compiled_apps_grant() {
    let card = br#"component Card:
  state status = "Ready"
  action copy:
    copyText(status)
    status = "Copied"
  view:
    column:
      button "Copy" press=copy testId="copy"
      text status testId="status"

test "copy the card":
  tap "copy"
  expect text "status" == "Copied"
"#;
    let granted =
        br#"{"app":{"id":"org.example.card","name":"Card"},"grants":["clipboard.write"]}"#;
    let plain = br#"{"app":{"id":"org.example.card","name":"Card"}}"#;
    for (root, nested, allowed) in [
        (granted.as_slice(), plain.as_slice(), true),
        (plain.as_slice(), granted.as_slice(), false),
    ] {
        let files: Files = &[
            (
                "app.contract",
                b"component App:\n  view:\n    text \"Home\"\n",
            ),
            ("app.json", root),
            ("screens/Card.contract", card),
            ("screens/app.json", nested),
        ];
        let (out, _) = run("exact test screens/Card.contract", files);
        assert_eq!(out.exit_code == 0, allowed, "{out:?}");
        if !allowed {
            assert!(
                out.findings
                    .iter()
                    .any(|f| f.message.contains("clipboard.write")),
                "{out:?}"
            );
        }
    }
}

#[test]
fn check_pairs_unsupported_bindings_with_their_own_repairs() {
    let source = r#"component App:
  view:
    column wakelock="screen" orientationlock="current":
      textarea aria-label="Message" field-sizing="content" resize="vertical"
      button "Save" -exact-control-size="small"
      list virtualized=true height=100 scroll-start="end":
        for i in range(80) key=i:
          text i
"#;
    for host in ["ios", "macos", "android"] {
        let (report, _) = run(
            &format!("exact check {host}"),
            &[("app.contract", source.as_bytes())],
        );
        let field = if matches!(host, "ios" | "macos") {
            (
                "value.style.field_sizing",
                "field-sizing",
                "`input` handler",
                true,
            )
        } else {
            ("style.field_sizing", "field-sizing", "rows", true)
        };
        for (key, spelling, hint, refused) in [
            (
                "style.control_size",
                "-exact-control-size",
                "default size",
                host != "ios",
            ),
            (
                "list.window-policy",
                "scroll-start",
                "scroll-start=\"start\"",
                host != "ios",
            ),
            ("prop.wakelock", "wakelock", "awake", host == "macos"),
            (
                "prop.orientationlock",
                "orientationlock",
                "orientation",
                true,
            ),
            field,
        ]
        .into_iter()
        .chain((host == "macos").then_some((
            "value.style.resize",
            "resize",
            "textarea",
            true,
        ))) {
            let finding = report.findings.iter().find(|d| {
                d.actual.as_deref().is_some_and(|actual| {
                    actual == key || actual.strip_prefix("value.") == Some(key)
                })
            });
            assert_eq!(finding.is_some(), refused, "{host} {key} {report:?}");
            let Some(diagnostic) = finding else { continue };
            assert_eq!(diagnostic.actual.as_deref(), Some(key));
            let range = diagnostic.range.as_ref().unwrap();
            assert_eq!(&source[range.start..range.end], spelling, "{host} {key}");
            let repair = diagnostic.expected.as_deref().unwrap_or_default();
            assert!(
                repair.contains(hint) && diagnostic.message.contains(repair),
                "{host} {key} {diagnostic:?}"
            );
        }
    }
}

#[test]
fn native_clipboard_package_write_uses_the_app_grant() {
    let source = br#"use writeText from "@exact/clipboard"
component App:
  action copy:
    writeText(text="hi")
  view:
    button "Copy" press=copy
"#;
    for host in ["ios", "macos", "android"] {
        let manifest = br#"{"app":{"id":"org.example.notes","name":"Notes"},"packages":["@exact/clipboard"],"grants":["clipboard.write"]}"#;
        let (out, _) = run(
            &format!("exact check {host} app.contract"),
            &[("app.contract", source), ("app.json", manifest)],
        );
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
        let ungranted =
            br#"{"app":{"id":"org.example.notes","name":"Notes"},"packages":["@exact/clipboard"]}"#;
        let (denied, _) = run(
            &format!("exact check {host} app.contract"),
            &[("app.contract", source), ("app.json", ungranted)],
        );
        assert_ne!(denied.exit_code, 0);
        assert!(
            denied
                .findings
                .iter()
                .any(|f| f.message.contains("clipboard.write")),
            "{host}: {:?}",
            denied.findings
        );
    }
}

#[test]
fn ios_vector_refusals_locate_each_dynamic_operand() {
    let source = r#"component App:
  state d = "M0 0 L100 100"
  state w = 7
  state on = true
  view:
    svg width=40 height=40 viewBox="0 0 100 100":
      path fill="gray" d=d stroke-width=w stroke-opacity=(on ? 0.4 : 1) stroke-miterlimit=w
      circle cx=w cy=50 r=w fill=(on ? "red" : "blue")
"#;
    let (report, _) = run("exact check ios", &[("app.contract", source.as_bytes())]);
    let mut operands = Vec::new();
    for diagnostic in &report.findings {
        if diagnostic.actual.as_deref() != Some("host.ios.vector") {
            continue;
        }
        let range = diagnostic.range.as_ref().unwrap();
        let attr = &source[range.start..range.end];
        assert!(
            diagnostic.message.contains(&format!("dynamic {attr}")),
            "{diagnostic:?}"
        );
        assert!(diagnostic.expected.as_ref().unwrap().contains("literal"));
        operands.push(attr);
    }
    operands.sort_unstable();
    assert_eq!(operands, ["cx", "stroke-miterlimit"], "{report:?}");
}

#[test]
fn conditional_root_drawing_names_a_parent_that_admits_the_same_shapes() {
    let source = r#"component App:
  state on = true
  view:
    svg width=40 height=40 viewBox="0 0 100 100":
      if on:
        circle cx=50 cy=50 r=8 fill="gray"
"#;
    let check = |src: &str| run("exact check ios", &[("app.contract", src.as_bytes())]).0;
    let refused = check(source);
    let issue = refused
        .findings
        .iter()
        .find(|f| f.actual.as_deref() == Some("regions.container"))
        .unwrap();
    let span = issue.range.as_ref().unwrap();
    assert_eq!(&source[span.start..span.end], "svg");
    assert!(issue.message.contains("column"), "{issue:?}");
    let (view, drawing) = source.split_once("    svg").unwrap();
    let inside = drawing.trim_end().replace('\n', "\n  ");
    let fixed = format!("{view}    column:\n      svg{inside}\n");
    let accepted = check(&fixed);
    assert_eq!(accepted.exit_code, 0, "{accepted:?}");
    // An unrelated region failure must not blame the already-parented drawing.
    let sibling = format!("{fixed}      svg width=20 height=20:\n        g:\n          if on:\n            circle cx=5 cy=5 r=4\n");
    let nested = check(&sibling);
    assert_ne!(nested.exit_code, 0);
    assert!(
        nested
            .findings
            .iter()
            .all(|f| !f.message.contains("Wrap the root")),
        "{nested:?}"
    );
}

#[test]
fn preview_locates_only_the_refused_literal_link_properties() {
    let source = b"component App:\n  view:\n    column:\n      link href=\"/\":\n        text \"Home\"\n      link href=\"settings\":\n        text \"Settings\"\n      link href=\"details\":\n        text \"Details\"\n";
    let (check, _) = run("exact check --strict", &[("app.contract", source)]);
    let [finding] = check.findings.as_slice() else {
        panic!("{:?}", check.findings)
    };
    assert_eq!(finding.actual.as_deref(), Some("value.prop.href"));
    let ranges: Vec<_> = finding
        .range
        .iter()
        .chain(finding.related.iter().map(|r| &r.range))
        .map(|r| {
            assert_eq!(&source[r.start as usize..r.end as usize], b"href");
            (r.line, r.column)
        })
        .collect();
    assert_eq!(ranges, [(6, 12), (8, 12)]);
}

#[test]
fn hostless_tests_build_imported_data_in_the_cli() {
    let files: Files = &[
        (
            "app.contract",
            br#"type Item = { title: string }
component App:
  resource item = load() as shape Item else empty(title="Loading")
  view:
    text item.title testId="status"
"#,
        ),
        (
            "app.json",
            br#"{"app":{"id":"dev.exact.items","name":"Items"}}"#,
        ),
        (
            "app.test.contract",
            br#"test "read imported item"
  clock settle
  expect text "status" == "Hill"
  expect state item.title == "Hill"
"#,
        ),
        ("app.ts", b"export { load } from './items';"),
        (
            "items.ts",
            b"import item from './item.json'; export const load = () => item;",
        ),
        ("item.json", br#"{"title":"Hill"}"#),
    ];
    let (out, _) = run("exact test app.test.contract", files);
    if exact_js_ts_build::Tools::resolve().is_err() {
        assert_ne!(out.exit_code, 0);
        let message = &out.findings[0].message;
        assert!(
            message.contains("EXACT_TS_TOOLS_DIR") && message.contains("./items"),
            "{message}"
        );
        return;
    }
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    let (missing, _) = run("exact test app.test.contract", &files[..files.len() - 1]);
    assert_ne!(missing.exit_code, 0);
    assert!(
        missing.findings[0].message.contains("item.json"),
        "{missing:?}"
    );
}
