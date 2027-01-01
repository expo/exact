//! A plain vertical list hides its far rows from the render tree only (LLP 1172.002 E6).
use super::{acquire_simulator, compile_swift, repo_root, run_on_sim, style_harness};
use std::{fs, process::Command};

const PROBE: &str = include_str!("RowCullProbe.swift");
// Each replacement is a Swift expression. Only the mutated build reads the fault number.
const SEEDS: &[(&str, &str, &str)] = &[
    (
        "super.isHidden && RowCull.owner(layer) == nil",
        "super.isHidden",
        "a culled row left accessibility",
    ),
    ("RowCull.release(layer)", "()", "the scene's hide was lost"),
    (
        "child.animationKeys() == nil",
        "true",
        "an animating row was hidden",
    ),
    (
        "previous != nil || !child.isHidden",
        "true",
        "a row the scene hid read as shown",
    ),
    (
        "frame.height > band.height",
        "false",
        "a far row stayed in the render tree",
    ),
    (
        "down > 1 && down > across",
        "down <= 1 || down > across",
        "a list that fits stayed culled",
    ),
    (
        "port.insetBy(dx: 0, dy: -200)",
        "port",
        "the band missed 200 pt",
    ),
    (
        "!hiddenForHit(view) && view.alpha > 0.01",
        "!view.isHidden && view.alpha > 0.01",
        "a culled row answered its own hit",
    ),
    (
        "child.animationKeys() == nil",
        "child.animationKeys() == nil || child.bounds.height > band.height",
        "a moving section's rows were culled",
    ),
    (
        "scroll.window != nil",
        "true",
        "a list that left the window kept its rows culled",
    ),
    (
        "pictures == 0",
        "true",
        "a shared picture lost its culled rows",
    ),
    (
        "show(child)",
        "previous === self ? show(child) : ()",
        "a row moved into another list stayed culled",
    ),
    (
        "hiddenForHit(view)",
        "view.isHidden",
        "mayHit visited a culled descendant",
    ),
    (
        "down > across",
        "across <= 1",
        "26 pt of sideways overflow disabled culling",
    ),
    (
        "down > across",
        "down >= across",
        "a two-axis list stayed culled",
    ),
    (
        "visit(view)",
        "visit(view.window ?? view)",
        "sharing paused another session",
    ),
    (
        "include(ancestor)",
        "ancestor is SessionView ? visit(ancestor) : include(ancestor)",
        "sharing paused a sibling list",
    ),
    (
        "show(child)",
        "previous?.scroll == nil ? () : show(child)",
        "a moved paint layer stayed culled",
    ),
];
const REASON: &str = "sideways travel equals or exceeds vertical travel";
const PLAIN: &str = r#"
import UIKit
@main @MainActor struct Plain {
  static func main() {
    for cls in [SceneBox.self, SceneControl.self] as [UIView.Type] {
      for method in [#selector(getter: UIView.isHidden), #selector(setter: UIView.isHidden)] {
        precondition(class_getMethodImplementation(cls, method) == class_getMethodImplementation(class_getSuperclass(cls), method))
      }
    }
    print("sizes", class_getInstanceSize(SceneBox.self), class_getInstanceSize(SceneControl.self))
  }
}
"#;

#[test]
fn row_cull_leaves_only_the_render_tree_with_w1_seeds() {
    let apple = repo_root().join("apple");
    let tmp = tempfile::tempdir().unwrap();
    let stubs = tmp.path().join("Stubs.swift");
    fs::write(&stubs, style_harness::source().replacen("@main\n", "", 1)).unwrap();
    let style = fs::read_to_string(apple.join("swift/Style.swift")).unwrap();
    let cull = fs::read_to_string(apple.join("row-cull/RowCull.swift")).unwrap();
    let build = |name: &str, style: &str, cull: Option<&str>| {
        let s = tmp.path().join("Style.swift");
        let c = tmp.path().join("RowCull.swift");
        let probe = tmp.path().join("Probe.swift");
        let mut files = vec![
            s.clone(),
            stubs.clone(),
            probe.clone(),
            apple.join("clipboard/MountedPicture.swift"),
            apple.join("development/Visibility.swift"),
            apple.join("controls/ControlLabel.swift"),
            apple.join("swift/Snap.swift"),
            apple.join("swift/Reveal.swift"),
            apple.join("reveal/RevealOffset.swift"),
        ];
        fs::write(&s, style).unwrap();
        if let Some(cull) = cull {
            fs::write(&c, cull).unwrap();
            files.extend([c, apple.join("row-cull/Hooks.swift")]);
            fs::write(probe, format!("let rowCullDevelopment = true\n{PROBE}")).unwrap();
        } else {
            fs::write(probe, PLAIN).unwrap();
        }
        let bin = tmp.path().join(name);
        compile_swift(
            &files.iter().map(|p| p.as_path()).collect::<Vec<_>>(),
            &["BOX_PAINT", "NAV_CHROME", "VIEWPORT", "SCROLL"],
            &bin,
        );
        bin
    };
    let plain = build("plain", &style, None);
    let clean = build("row_cull", &style, Some(&cull));
    let mut style = style;
    let mut cull = cull;
    for (i, &(anchor, fault, _)) in SEEDS.iter().enumerate() {
        let choice = format!("(fault == {i} ? ({fault}) : ({anchor}))");
        // The last visibility read in Style is the one in mayHit.
        if let Some(at) = style.rfind(anchor) {
            style.replace_range(at..at + anchor.len(), &choice);
        } else {
            assert!(cull.contains(anchor), "missing seed anchor {anchor}");
            cull = cull.replace(anchor, &choice);
        }
    }
    let cull = cull.replace("explained = true", "explained = fault != -1");
    let cull = format!("let fault = Int(CommandLine.arguments[1])!\n{cull}");
    let seeded = build("seeded", &style, Some(&cull));
    let Some(sim) = acquire_simulator() else {
        eprintln!("no simulator runtime; verified compilation only");
        return;
    };
    let off = run_on_sim(&sim, &plain);
    assert!(
        off.status.success(),
        "{}",
        String::from_utf8_lossy(&off.stderr)
    );
    let out = run_on_sim(&sim, &clean);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("ROW_CULL_PASSED"),
        "{stderr}"
    );
    assert_eq!(
        stdout.lines().next(),
        String::from_utf8_lossy(&off.stdout).lines().next()
    );
    eprintln!("{stdout}");
    assert_eq!(stderr.matches(REASON).count(), 1, "{stderr}");
    let run = |fault: &str| {
        Command::new("xcrun")
            .args(["simctl", "spawn", &sim.udid])
            .arg(&seeded)
            .arg(fault)
            .output()
            .unwrap()
    };
    let repeated = run("-1");
    assert!(
        repeated.status.success()
            && String::from_utf8_lossy(&repeated.stderr)
                .matches(REASON)
                .count()
                > 1,
        "{}",
        String::from_utf8_lossy(&repeated.stderr)
    );
    for (i, &(_, _, expected)) in SEEDS.iter().enumerate() {
        let out = run(&i.to_string());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains(expected),
            "seed ({expected}): {stderr}"
        );
        eprintln!("refused: {expected}");
    }
}
