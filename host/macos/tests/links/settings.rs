//! A minimal settings display still needs the preferences store before its first frame.
use exact_macos::{build::preview_recipe_args, MacosAppConfig};

#[test]
fn standalone_appkit_links_root_settings_only_for_persisted_slots() {
    let config = MacosAppConfig::defaults_for("units");
    for (marker, expected) in [
        (" persist", true),
        (" persist\n  action clear\n    forget units", true),
        (" restore", false),
        ("", false),
    ] {
        let plan = contract::compile(&format!(
            "component App\n  state units = \"cm\"{marker}\n  view\n    text units\n"
        ))
        .unwrap();
        for release in [true, false] {
            let (selection, args) = preview_recipe_args(&plan, &config, release).unwrap();
            assert_eq!(
                args.iter().any(|a| a.contains("exact_root_settings")),
                expected
            );
            assert_eq!(
                args.iter().any(|a| a.contains("exact_forget")),
                marker.contains("forget")
            );
            let restore = marker == " restore";
            assert_eq!(
                args.iter().any(|a| a.contains("exact_restoration_state")),
                restore
            );
            assert_eq!(selection.no_std, release && !expected && !restore);
            let (_, swift) = exact_macos::links::emit_links(&selection);
            assert_eq!(swift.contains("--exact-settings-dir"), expected);
            assert_eq!(swift.contains("class MacWindowRecord:"), restore);
            for hook in [
                "waitsForMacRestoration",
                "finishMacRestoration",
                "restoredMacPrimary",
                "enableMacRestoration",
                "saveMacWindows",
            ] {
                assert_eq!(swift.matches(&format!("func {hook}(")).count(), 1, "{hook}");
            }
        }
    }
}

#[test]
fn direct_window_restoration_declares_navigation_once() {
    let mut config = MacosAppConfig::defaults_for("library");
    config.worker_engine = false;
    for source in [
        include_str!("../mail/restore.contract"),
        "component App:\n  state selection = 0 restore\n  view:\n    text selection\n",
    ] {
        let plan = contract::compile(source).unwrap();
        let (selection, _) = preview_recipe_args(&plan, &config, true).unwrap();
        let (mut header, _) = exact_macos::links::emit_links(&selection);
        if selection.captured.is_none() {
            header = header.replace(
                "#include \"Session.h\"",
                include_str!("../../../../apple/include/Session.h"),
            );
        }
        for name in ["export_nav(", "restore_nav("] {
            assert_eq!(header.matches(name).count(), 1, "{name}");
        }
    }
}

#[test]
fn splits_use_the_contract_probe_entry_only_with_persisted_slots() {
    let config = MacosAppConfig::defaults_for("panes");
    for persist in [false, true] {
        let marker = if persist { " persist" } else { "" };
        let source = include_str!("../panes/app.contract")
            .replace("state owns = false", &format!("state owns = false{marker}"));
        let plan = contract::compile(&source).unwrap();
        for release in [true, false] {
            let (selection, args) = preview_recipe_args(&plan, &config, release).unwrap();
            let (header, swift) = exact_macos::links::emit_links(&selection);
            assert!(swift.contains("struct MacSplitSetting"));
            assert!(swift.contains("class ProbeFailure"));
            assert_eq!(
                args.iter().any(|a| a.contains("exact_root_settings")),
                persist
            );
            assert_eq!(
                header.contains("void exact_mac_prepare_probe_settings"),
                persist
            );
            assert_eq!(
                swift.contains("func exact_mac_prepare_probe_settings"),
                !persist
            );
        }
    }
}

#[test]
fn standalone_appkit_shares_saves_only_for_a_second_window_and_persisted_slots() {
    let config = MacosAppConfig::defaults_for("draft");
    for (marker, target, expected) in [
        (" persist", " target=\"editor\"", true),
        (" persist", "", false),
        ("", " target=\"editor\"", false),
    ] {
        let plan = contract::compile(&format!(
            "routes nav:\n  home \"/\":\n    editor \"/editor\"\ncomponent App:\n  state draft = \"\"{marker}\n  action follow(url: string):\n    nav = go(nav, url)\n  view:\n    main navigate=follow navigationKey=`${{top(nav).id}}`:\n      text draft\n      link href=\"/editor\"{target}:\n        text \"Open editor\"\n"
        ))
        .unwrap();
        for release in [true, false] {
            let (_, args) = preview_recipe_args(&plan, &config, release).unwrap();
            assert_eq!(
                args.iter().any(|a| a.contains("exact_shared_settings")),
                expected,
                "{marker:?} {target:?} release {release}"
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn probe_observer_keeps_the_first_settings_failure() {
    use std::{path::Path, process::Command};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = tempfile::tempdir().unwrap();
    // The Mac build selects Swift 5; Swift 6 refuses what Swift 5 only warns about.
    // Like the other native probes, this runs in the hourly full suite, not the gate.
    for version in ["5", "6"] {
        let binary = dir.path().join(format!("probe{version}"));
        let built = Command::new("xcrun")
            .args(["swiftc", "-parse-as-library", "-warnings-as-errors"])
            .args(["-swift-version", version])
            .arg(root.join("swift/ProbeSettings.swift"))
            .arg(root.join("tests/ProbeFailure.swift"))
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        for refuse in [false, true] {
            let mut run = Command::new(&binary);
            run.arg("--exact-settings-dir")
                .args(refuse.then_some("--refuse"));
            let run = run.output().unwrap();
            assert!(
                run.status.success(),
                "{}",
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
}
