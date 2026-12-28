//! The launcher aliases in the staged manifest and in a packaged one.

use super::app_icon;
use contract::LauncherIcons;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const LAUNCHER: &str = "exact.modules.exact_app_icon.LauncherActivity";

fn settings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules/packages/app-icon/tests/settings")
}

fn icons() -> LauncherIcons {
    let manifest = contract::Manifest::read(&settings()).unwrap();
    manifest.launcher_icons(&settings()).unwrap()
}

#[test]
fn only_an_app_with_alternate_icons_has_aliases() {
    let base = crate::hybrid_verify::hybrid_manifest(29);
    let xml = app_icon::aliases(&base, &icons()).unwrap();
    let (activity, aliases) = xml.split_once(LAUNCHER).unwrap();
    assert!(!activity.contains("android.intent.category.LAUNCHER"));
    assert_eq!(aliases.matches("<activity-alias ").count(), 4);
    let alias = |name: &str| {
        let (_, rest) = aliases
            .split_once(&format!("android:name=\"exact.android.AppIcon{name}\""))
            .unwrap();
        rest.split_once('>').unwrap().0
    };
    assert!(!alias("").contains("android:enabled") && !alias("").contains("android:icon"));
    assert!(alias(".Night").contains("@mipmap/exact_app_icon_night"));
    assert!(alias(".paper").contains(r#"android:enabled="false""#));
    // A retired name keeps the app in the launcher of an update, with the app's own icon.
    assert!(alias(".linen").contains(r#"android:enabled="false""#));
    assert!(!alias(".linen").contains("android:icon"));

    // An app without other icons keeps the prebuilt manifest.
    let app = tempfile::tempdir().unwrap();
    std::fs::write(
        app.path().join("app.contract"),
        "component App:\n  view:\n    text \"Hi\"\n",
    )
    .unwrap();
    std::fs::write(
        app.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.plain","name":"Plain"}}"#,
    )
    .unwrap();
    let plan = contract::compile_path(&app.path().join("app.contract")).unwrap();
    let out = tempfile::tempdir().unwrap();
    let staged = out.path().join("staged");
    super::stage_android_native_views(&plan, app.path(), &staged).unwrap();
    assert!(!staged.exists());
}

fn tree(aliases: &str) -> String {
    let android = "http://schemas.android.com/apk/res/android:";
    format!(
        "      E: application (line=9)\n          E: activity (line=10)\n            A: {android}name(0x01010003)=\"exact.android.ExactActivity\" (Raw: \"\")\n            A: {android}exported(0x01010010)=true\n{aliases}      E: queries (line=90)\n"
    )
}

fn filter() -> String {
    let name = "A: http://schemas.android.com/apk/res/android:name(0x01010003)=";
    format!(
        "              E: intent-filter (line=12)\n                  E: action (line=13)\n                    {name}\"android.intent.action.MAIN\" (Raw: \"\")\n                  E: category (line=14)\n                    {name}\"android.intent.category.LAUNCHER\" (Raw: \"\")\n"
    )
}

/// What `aapt2` prints for the entries that `aliases` writes.
fn packaged() -> String {
    let android = "            A: http://schemas.android.com/apk/res/android:";
    let mut xml = format!("          E: activity (line=11)\n{android}name(0x01010003)=\"{LAUNCHER}\" (Raw: \"\")\n{android}exported(0x01010010)=false\n");
    for (suffix, icon, enabled) in [
        ("", false, true),
        (".paper", true, false),
        (".Night", true, false),
        (".linen", false, false),
    ] {
        xml.push_str("          E: activity-alias (line=11)\n");
        if icon {
            xml.push_str(&format!("{android}icon(0x01010002)=@0x7f010000\n"));
        }
        xml.push_str(&format!(
            "{android}name(0x01010003)=\"exact.android.AppIcon{suffix}\" (Raw: \"\")\n"
        ));
        if !enabled {
            xml.push_str(&format!("{android}enabled(0x0101000e)=false\n"));
        }
        xml.push_str(&format!("{android}exported(0x01010010)=true\n{android}targetActivity(0x01010202)=\"{LAUNCHER}\" (Raw: \"\")\n{}", filter()));
    }
    tree(&xml)
}

#[test]
fn a_packaged_manifest_has_the_aliases_that_the_app_lists() {
    let png: &[u8] = b"";
    let files = ["paper", "night"].map(|n| format!("res/mipmap-anydpi-v26/exact_app_icon_{n}.xml"));
    let entries: HashMap<&str, &[u8]> = files.iter().map(|f| (f.as_str(), png)).collect();
    let dex = HashSet::from([LAUNCHER.to_owned()]);
    let icons = icons();
    let good = packaged();
    // The other checks see the app's activity with the launcher entry.
    let plain = tree(&filter());
    for icons in [Some(&icons), None] {
        let checked = app_icon::check(&good, icons, &entries, &dex).unwrap();
        assert_eq!(checked.as_deref(), Some(&*plain));
    }
    let none = LauncherIcons::default();
    assert_eq!(
        app_icon::check(&plain, Some(&none), &entries, &dex),
        Ok(None)
    );

    let android = "            A: http://schemas.android.com/apk/res/android:";
    for (from, to) in [
        // A chosen or retired alias is missing.
        ("AppIcon.linen".into(), "AppIcon.other"),
        ("AppIcon.paper".into(), "AppIcon.other"),
        // An alias shows a second icon, has none, or cannot start.
        (format!("{android}enabled(0x0101000e)=false\n"), ""),
        (format!("{android}icon(0x01010002)=@0x7f010000\n"), ""),
        ("category.LAUNCHER".into(), "category.INFO"),
        (
            format!("targetActivity(0x01010202)=\"{LAUNCHER}\""),
            "targetActivity(0x01010202)=\"other\"",
        ),
        (
            "exported(0x01010010)=false".into(),
            "exported(0x01010010)=true",
        ),
    ] {
        let bad = good.replacen(&*from, to, 1);
        assert_ne!(bad, good, "{from}");
        assert!(
            app_icon::check(&bad, Some(&icons), &entries, &dex).is_err(),
            "{from}"
        );
    }
    assert!(app_icon::check(&good, Some(&none), &entries, &dex).is_err());
    assert!(app_icon::check(&plain, Some(&icons), &entries, &dex).is_err());
    assert!(app_icon::check(&good, Some(&icons), &HashMap::new(), &dex).is_err());
    assert!(app_icon::check(&good, Some(&icons), &entries, &HashSet::new()).is_err());
    let twice = good.replacen(
        &format!("{android}exported(0x01010010)=true\n"),
        &format!("{android}exported(0x01010010)=true\n{}", filter()),
        1,
    );
    assert!(app_icon::check(&twice, Some(&icons), &entries, &dex).is_err());
}
