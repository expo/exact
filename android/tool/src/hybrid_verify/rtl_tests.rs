use super::*;
use crate::native_views::stage_android_native_views;
use std::fs;

const FLAG: &str =
    "        A: http://schemas.android.com/apk/res/android:supportsRtl(0x010103af)=true\n";

/// An app without modules that has a table of strings for each of `languages`.
fn localized(languages: &[&str]) -> (tempfile::TempDir, exact_plan::Plan) {
    let dir = tempfile::tempdir().unwrap();
    let strings = dir.path().join("app/strings");
    fs::create_dir_all(&strings).unwrap();
    for name in languages {
        fs::write(strings.join(format!("{name}.json")), r#"{"hi": "Hi"}"#).unwrap();
    }
    let app = strings.with_file_name("app.contract");
    let base = languages[0];
    fs::write(
        app.with_file_name("app.json"),
        format!(r#"{{"app":{{"id":"dev.exact.rtl","name":"RTL"}},"lang":"{base}"}}"#),
    )
    .unwrap();
    fs::write(&app, "component App:\n  view:\n    text t(\"hi\")\n").unwrap();
    let plan = contract::compile_path(&app).unwrap();
    (dir, plan)
}

#[test]
fn a_right_to_left_language_turns_native_layouts_without_any_module() {
    for (languages, turns) in [
        (&["en", "ar"][..], true),
        (&["en", "he"], true),
        (&["en", "fr"], false),
    ] {
        let (dir, plan) = localized(languages);
        let out = dir.path().join("staged");
        stage_android_native_views(&plan, &dir.path().join("app"), &out).unwrap();
        assert_eq!(out.exists(), turns, "{languages:?}");
        if turns {
            let manifest = fs::read_to_string(out.join("AndroidManifest.xml")).unwrap();
            assert_eq!(manifest.matches("supportsRtl").count(), 1);
            assert!(manifest.contains(r#"<application android:supportsRtl="true""#));
        }
    }
}

#[test]
fn an_apk_supports_right_to_left_layouts_exactly_with_the_language() {
    let verify = |languages: &[&str], flag: &str| {
        let opts = HybridVerifyOptions {
            unstripped_android: Some("android.so".into()),
            ..Default::default()
        };
        let exp = HybridExpectation {
            manifest: None,
            package: "dev.exact.rtl".into(),
            world: None,
            surfaces: false,
            min_sdk: 29,
            allow_cleartext: false,
            surfaces: false,
        };
        let mut tools = MockTools::plain(&exp.package, false);
        for name in ["create", "refresh"] {
            let export = format!("Java_exact_android_WallClockNative_{name}");
            tools.android_exports += &format!("{export} T 00001000 00000010\n");
            tools.android_symbols += &format!("0000000000001000 T {export}\n");
        }
        let element = tools.tree.find("      E: application").unwrap();
        let attributes = element + tools.tree[element..].find('\n').unwrap() + 1;
        tools.tree.insert_str(attributes, flag);
        let apk = build_zip(
            &[
                ("AndroidManifest.xml", b"manifest", 0),
                ("resources.arsc", b"res", 0),
                (
                    "classes.dex",
                    &minimal_dex("Lexact/android/WallClockNative;"),
                    0,
                ),
                ("assets/app.plan", &localized(languages).1.encode(), 0),
                ("lib/arm64-v8a/libexact_android.so", &elf(PAGE), 0),
            ],
            true,
        );
        verify_hybrid_with(&apk, &opts, &exp, &tools).map(|_| ())
    };
    verify(&["en", "ar"], FLAG).unwrap();
    verify(&["en", "fr"], "").unwrap();
    for flag in ["", &FLAG.replace("true", "false"), &FLAG.repeat(2)] {
        let error = verify(&["en", "ar"], flag).unwrap_err();
        assert!(error.contains("supportsRtl"), "{flag:?}: {error}");
    }
    assert!(verify(&["en", "fr"], FLAG).is_err());
}
