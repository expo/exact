use super::*;
use crate::hybrid_verify::widgets::*;
use crate::widgets::CLASS;
use std::collections::HashSet;

const TREE: &str = "      E: application (line=2)\n";

fn receiver(slug: &str) -> String {
    format!("          E: receiver (line=6)\n            A: http://schemas.android.com/apk/res/android:name(0x01010003)=\"{CLASS}{slug}\" (Raw: \"{CLASS}{slug}\")\n            A: http://schemas.android.com/apk/res/android:exported(0x01010010)=false\n              E: intent-filter (line=7)\n")
}

/// Checks an APK with these receivers, and with the plans, classes and library of `slugs`.
fn verify(receivers: &str, slugs: &[&str], library: bool) -> Result<String> {
    let mut names: Vec<_> = slugs
        .iter()
        .flat_map(|s| {
            [
                format!("{PLANS}{s}.plan"),
                format!("res/xml/exact_widget_{s}.xml"),
            ]
        })
        .collect();
    let mut dex: HashSet<_> = slugs.iter().map(|slug| format!("{CLASS}{slug}")).collect();
    if library {
        names.push(LIB.into());
        dex.insert(NATIVE.into());
    }
    let entries = names.iter().map(|name| (&**name, &[][..])).collect();
    let tools = MockTools::plain("a.b", false)
        .with_android_exports("Java_exact_android_WidgetNative_frame T 00001000 00000010\n");
    let manifest = contract::Manifest {
        json: serde_json::json!({"widgets": [{"kind": "a", "component": "Next", "props": "Card",
            "refresh": "next", "families": ["systemSmall"], "preview": {}}]}),
        id: "a.b".into(),
        name: "A".into(),
        declared: true,
    };
    check(
        &format!("{TREE}{receivers}"),
        &entries,
        &dex,
        Some(&manifest),
        &tools,
    )
}

#[test]
fn an_apk_has_the_receivers_of_app_json_and_their_parts() {
    assert_eq!(verify(&receiver("61"), &["61"], true).unwrap(), TREE);
    let another = "          E: receiver (line=9)\n            A: http://schemas.android.com/apk/res/android:name(0x01010003)=\"a.Other\"\n";
    let kept = verify(&(receiver("61") + another), &["61"], true).unwrap();
    assert_eq!(kept, format!("{TREE}{another}"));
    for (receivers, slugs, library, said) in [
        (receiver("61"), &["61"][..], false, "widgets need"),
        (receiver("61"), &[], true, "disagree"),
        (String::new(), &["61"], true, "disagree"),
        (
            receiver("61").replace("=false", "=true"),
            &["61"],
            true,
            "exported",
        ),
        (receiver("61").repeat(2), &["61"], true, "two receivers"),
        (receiver("62"), &["62"], true, "app.json declares"),
        (String::new(), &[], true, "violates P9"),
    ] {
        let refused = verify(&receivers, slugs, library).unwrap_err();
        assert!(refused.contains(said), "{refused}");
    }
    // A build can leave the widgets out.
    assert_eq!(verify("", &[], false).unwrap(), TREE);
}
