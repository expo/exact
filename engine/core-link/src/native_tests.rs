use super::*;

#[test]
fn capped_bodies_check_jump_targets_after_selecting_the_handlers() {
    let mut code = exact_plan::asm::Asm::new();
    let start = code.label();
    code.place(start).jump(start);
    let wire = code.finish();
    let bodies = BTreeSet::from([exact_plan::CodeSlice::borrowed(&wire)]);
    let err = capped_bodies(&mut String::new(), bodies).unwrap_err();
    assert!(err.contains("backward jump"), "{err}");
}

#[test]
fn android_links_refuse_missing_canvas_effects() {
    for (style, reason) in [
        (r#"transition="translate -exact-spring()""#, "translate"),
        (r#"transition="all 1s, translate 0s""#, "opacity"),
        (r#"transition=(on ? "opacity 2s" : "none")"#, "opacity"),
        ("transition=timing", "literal"),
        (r#"border-right-style="dashed""#, "solid"),
    ] {
        let plan = contract::compile(&format!(
            r#"component App:
  state on = false
  state timing = "none"
  action update(value: string):
    timing = value
  view:
    view {style}
"#
        ))
        .unwrap();
        for host in [AdmissionHost::AndroidCanvas, AdmissionHost::AndroidHybrid] {
            let target = NativeTarget {
                host,
                scene_admission: None,
            };
            let message = require_presenters(&plan, Some(target)).expect_err(style);
            assert!(message.contains(reason), "{style} received {message}");
        }
    }
}

#[test]
fn android_placement_keeps_the_screen_and_clipboard_providers() {
    let plan = contract::compile(
        r#"component App:
  action copy:
    copyText("hi")
  view:
    column wakelock="screen"
      button "Copy" press=copy
"#,
    )
    .unwrap();
    assert_eq!(
        provider_mask(AdmissionHost::AndroidCanvas, &plan),
        exact_core_plan::WAKELOCK | exact_core_plan::CLIPBOARD_WRITER
    );
    // A build without screen support must refuse the same plan on both targets.
    let links = |host| {
        let target = NativeTarget {
            host,
            scene_admission: None,
        };
        emit_for(&plan, false, false, false, Some(target), false, false)
    };
    assert_eq!(
        links(AdmissionHost::AndroidCanvas),
        links(AdmissionHost::AndroidHybrid)
    );
}
