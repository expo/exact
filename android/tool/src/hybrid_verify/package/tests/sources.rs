//! Which Kotlin sources each feature of a plan ships, and which stubs stand in for the others.
use super::*;

#[test]
fn each_box_feature_ships_only_its_own_reader() {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace().unwrap().join(android::KOTLIN);
    let solid = r#" border="1px solid red""#;
    let dashed = r#" border="1px solid red" border-top-style="dashed""#;
    let shadow = r#" box-shadow="0 1px 2px red""#;
    let slop = r#" -exact-hit-slop="0 0 0 4px""#;
    let features = [
        ("geometry/HitSlop.kt", "HitSlopStub.kt"),
        ("paint/BorderPattern.kt", "BorderPatternStub.kt"),
        ("paint/BoxShadow.kt", "BoxShadowStub.kt"),
        ("press/PressFeedback.kt", "PressFeedbackStub.kt"),
        ("paint/ImageBlur.kt", "ImageBlurStub.kt"),
    ];
    for (style, selected) in [
        ("", None),
        (solid, None),
        (slop, Some(0)),
        (dashed, Some(1)),
        (shadow, Some(2)),
        (" -exact-press-opacity=0.5", Some(3)),
        (
            ":\n      :active:\n        #dot:\n          opacity=0.5\n      view#dot",
            Some(3),
        ),
        (
            "\n      image \"assets/a.png\" filter=\"blur(4px)\"",
            Some(4),
        ),
    ] {
        let body = format!("button \"Add\"{style}");
        let sources = Features::for_plan(&hello_plan(dir.path(), &body))
            .kotlin_sources(&root, dir.path())
            .unwrap();
        let has = |name: &str| sources.iter().any(|p| p.ends_with(name));
        for (i, (source, stub)) in features.into_iter().enumerate() {
            assert_eq!(has(source), selected == Some(i), "{source}{style}");
            assert_eq!(has(stub), selected != Some(i), "{stub}{style}");
        }
    }
}

#[test]
fn only_aria_actions_ship_the_actions_of_an_element() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let root = crate::workspace().unwrap().join(android::KOTLIN);
    for (actions, ships) in [("", false), (r#" aria-actions="reset""#, true)] {
        let source = format!(
            r#"component App:
  state quantity = 2
  action reset:
    quantity = 2
  view:
    column:
      text `${{quantity}} boxes`{actions}
      button "Reset" id="reset" press=reset
"#
        );
        write_contract(app, &source);
        let plan = android::compile(app, Some(app), false).unwrap();
        let sources = Features::for_plan(&plan)
            .kotlin_sources(&root, app)
            .unwrap();
        let has = |name: &str| sources.iter().any(|p| p.ends_with(name));
        assert_eq!(has("press/ElementActions.kt"), ships);
        assert_eq!(has("ElementActionsStub.kt"), !ships);
    }
}

#[test]
fn only_a_select_ships_its_menu() {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace().unwrap().join(android::KOTLIN);
    let select = r#"select aria-label="Size":
      option "Small" value="s""#;
    for (body, opens) in [(r#"text "Hello""#, false), (select, true)] {
        let sources = Features::for_plan(&hello_plan(dir.path(), body))
            .kotlin_sources(&root, dir.path())
            .unwrap();
        let has = |name: &str| sources.iter().any(|p| p.ends_with(name));
        assert_eq!(has("SelectMenuStub.kt"), !opens);
        assert_eq!(has("pickers/SelectMenu.kt"), opens);
    }
}

#[test]
fn only_a_field_selects_keyboard_motion() {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace().unwrap().join(android::KOTLIN);
    let drag = r#"scroll keyboardDismissMode="on-drag" height=200:
      text "Hello""#;
    let chat = r#"column:
      scroll keyboardDismissMode="on-drag" height=200:
        text "Hello"
      input value="" aria-label="Name""#;
    for (body, moves, scheme) in [
        (r#"text "Hello""#, false, false),
        (r#"text "Hello" color-scheme="dark""#, false, false),
        (r#"input value="" aria-label="Name""#, true, false),
        (drag, false, false),
        (chat, true, false),
        (
            r#"textarea aria-label="Note" color-scheme="dark""#,
            true,
            true,
        ),
    ] {
        let sources = Features::for_plan(&hello_plan(dir.path(), body))
            .kotlin_sources(&root, dir.path())
            .unwrap();
        let has = |name: &str| sources.iter().any(|p| p.ends_with(name));
        assert_eq!(has("KeyboardMotionStub.kt"), !moves);
        assert_eq!(has("keyboard/KeyboardMotion.kt"), moves);
        assert_eq!(has("KeyboardDismissalStub.kt"), body != chat);
        assert_eq!(has("keyboard/KeyboardDismissal.kt"), body == chat);
        assert_eq!(has("FieldSchemeStub.kt"), !scheme);
        assert_eq!(has("fields/FieldScheme.kt"), scheme);
    }
}

#[test]
fn source_catalog_selects_the_clock_and_language_list() {
    let root = crate::workspace().unwrap();
    let src = root.join(android::KOTLIN);
    let dir = tempfile::tempdir().unwrap();
    let file = root.join("semantics/corpus/localized/texts.contract");
    let app = "component App:\n  view:\n    text \"Hello\"\n";
    for plan in [
        contract::compile(app).unwrap(),
        contract::compile_path_source(&file, app).unwrap(),
    ] {
        check_resource_plan(None, &plan).unwrap();
        let features = Features::for_plan(&plan);
        let sources = features.kotlin_sources(&src, dir.path()).unwrap();
        let has = |name: &str| sources.iter().any(|p| p.ends_with(name));
        let localized = plan.locale.is_some();
        assert_eq!(
            features.link_flags.contains(&"--cfg=exact_localized"),
            localized
        );
        assert_eq!(
            features.link_flags.contains(&"--cfg=exact_wall_clock"),
            localized
        );
        assert_eq!(features.jni_map().contains("WallClockNative"), localized);
        assert_eq!(has("clock/ExactWallClock.kt"), localized);
        assert_eq!(has("ExactWallClockStub.kt"), !localized);
        assert_eq!(has("clock/PreferredLanguages.kt"), localized);
    }
    assert!(compile_only_classes(&src).any(|name| name == "PreferredLanguagesStubKt"));
}
