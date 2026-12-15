//! Hostless admission, layout, wire, and P9 Hello-isolation tests for Android
//! `field-sizing="content"` (`LLP 1245.001`).

#[cfg(all(exact_android_canvas, exact_native, exact_field_sizing))]
mod wire;

use exact_core_plan::{AdmissionHost, StyleColumn};
use std::fs;
use std::path::PathBuf;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn android_canvas_admits_controlled_content_sizing_and_refuses_invalid_or_portable() {
    let valid = contract::compile(
        r#"component App:
  state draft = ""
  action edit(v: string):
    draft = v
  view:
    textarea aria-label="Composer" field-sizing="content" value=draft input=edit
"#,
    )
    .expect("compile valid content-sized textarea");

    let links = exact_core_link::dynamic(StyleColumn::Web);
    let android = links
        .admit_on(AdmissionHost::AndroidCanvas, &valid, |_, _| {})
        .expect("admit on AndroidCanvas");
    assert!(
        android.missing.is_empty(),
        "AndroidCanvas must admit valid field-sizing=\"content\", missing: {:?}",
        android.missing
    );
    let portable = links
        .admit_on(AdmissionHost::Portable, &valid, |_, _| {})
        .expect("admit on Portable");
    assert!(
        portable.missing.contains_key("style.field_sizing"),
        "Portable host must continue refusing style.field_sizing: {:?}",
        portable.missing
    );

    // D1: dynamic mode, missing value, change-only draft, and single-line <input> are refused.
    for declaration in [
        r#"textarea aria-label="Draft" field-sizing="content" value=draft change=edit"#,
        r#"textarea aria-label="Draft" field-sizing="content" input=edit"#,
        r#"textarea aria-label="Draft" field-sizing=mode value=draft input=edit"#,
        r#"input aria-label="Draft" field-sizing="content" value=draft input=edit"#,
    ] {
        let source = format!(
            r#"component App:
  state draft = ""
  state mode = "content"
  action edit(v: string):
    draft = v
  view:
    {declaration}
"#
        );
        let plan = contract::compile(&source).expect("compile invalid declaration");
        let adm = links
            .admit_on(AdmissionHost::AndroidCanvas, &plan, |_, _| {})
            .expect("inspect invalid declaration");
        assert!(
            adm.missing.contains_key("value.style.field_sizing"),
            "AndroidCanvas must refuse `{declaration}` with value.style.field_sizing, got {:?}",
            adm.missing
        );
    }
}

#[test]
fn hello_and_fixed_textarea_pay_zero_field_sizing_and_stub_remains_inline_only() {
    let root = repo();
    let hello =
        contract::compile_path(&root.join("apps/hello/app.contract")).expect("compile apps/hello");
    assert!(
        !exact_core_link::plan_uses_growing_textarea(&hello),
        "apps/hello must not select Android field-sizing (P9)"
    );

    let fixed = contract::compile(
        r#"component App:
  state draft = ""
  action edit(v: string):
    draft = v
  view:
    textarea aria-label="Notes" field-sizing="fixed" rows=3 value=draft input=edit
"#,
    )
    .expect("compile fixed textarea");
    assert!(
        !exact_core_link::plan_uses_growing_textarea(&fixed),
        "field-sizing=\"fixed\" must not select growing textarea support (P9)"
    );

    let growing = contract::compile(
        r#"component App:
  state draft = ""
  action edit(v: string):
    draft = v
  view:
    textarea aria-label="Composer" field-sizing="content" value=draft input=edit
"#,
    )
    .expect("compile growing textarea");
    assert!(
        exact_core_link::plan_uses_growing_textarea(&growing),
        "field-sizing=\"content\" must select growing textarea support"
    );

    // P9 source contracts: GrowingFieldStub.kt contains only inline functions and const false;
    // build.sh gates --cfg exact_field_sizing, swaps GrowingField.kt, and deletes GrowingFieldStubKt.class.
    let stub = fs::read_to_string(
        root.join("android/hybrid/app/src/main/java/exact/android/GrowingFieldStub.kt"),
    )
    .expect("read GrowingFieldStub.kt");
    assert!(stub.contains("EXACT_FIELD_SIZING_ENABLED: Boolean = false"));
    for line in stub.lines().map(str::trim) {
        if line.contains("fun ") {
            assert!(
                line.contains("inline fun "),
                "GrowingFieldStub.kt must declare only inline functions for 0 B D8/R8 output: {line}"
            );
        }
        assert!(
            !line.starts_with("class ") && !line.starts_with("internal class "),
            "GrowingFieldStub.kt must declare no classes: {line}"
        );
    }

    let build_sh = fs::read_to_string(root.join("android/hybrid/build.sh")).expect("read build.sh");
    for needle in [
        "--has-field-sizing",
        "rustflags=\"--cfg exact_field_sizing $rustflags\"",
        "GrowingFieldStub.kt",
        "fields/GrowingField.kt",
        "GrowingFieldStubKt.class",
    ] {
        assert!(build_sh.contains(needle), "build.sh missing `{needle}`");
    }

    // 1,500-line source file cap across all touched Android hybrid Kotlin & Rust files.
    for rel in [
        "android/hybrid/src/fields.rs",
        "android/hybrid/src/delta.rs",
        "android/hybrid/app/src/main/java/exact/android/Scene.kt",
        "android/hybrid/app/src/main/java/exact/android/ExactFieldHost.kt",
        "android/hybrid/app/src/main/java/exact/android/GrowingFieldStub.kt",
        "android/hybrid/app/src/main/java/exact/android/fields/GrowingField.kt",
    ] {
        let count = fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("read {rel}: {e}"))
            .lines()
            .count();
        assert!(count <= 1500, "{rel} has {count} lines (cap 1500)");
    }
}

#[cfg(all(not(exact_core_product), not(all(exact_native, exact_field_sizing))))]
#[test]
fn non_product_session_without_exact_field_sizing_refuses_growing_textarea_fail_closed() {
    let plan = contract::compile(
        r#"component App:
  state draft = ""
  action edit(v: string):
    draft = v
  view:
    textarea aria-label="Composer" field-sizing="content" value=draft input=edit
"#,
    )
    .expect("compile growing textarea")
    .encode();
    let vp = exact_engine_api::Viewport {
        width: 360.0,
        height: 800.0,
        font: 16.0,
    };
    let err = exact_android::Session::boot(
        &plan,
        1,
        vp,
        exact_engine_api::SafeAreaInsets::default(),
        exact_android::FixedMeasure,
    )
    .err()
    .expect("missing exact_field_sizing must fail closed");
    assert!(
        err.contains("exact_field_sizing"),
        "expected exact_field_sizing refusal, got: {err}"
    );
}

#[cfg(all(exact_android_canvas, exact_native, exact_field_sizing))]
mod live_layout {
    use super::wire::Mirror;
    use exact_android::{AndroidMeasure, Session};
    use exact_engine_api::{Metrics, SafeAreaInsets, Viewport};

    /// Deterministic multiline measurer mirroring Android `TextMeasurer` (`Native.kt`):
    /// splits on `\n`, treats `\u{200b}` as zero-width caret placeholder, wraps at `max_width`
    /// with 10 dp per visible glyph, and returns `lines * line_height`.
    struct MultilineMeasure;

    impl AndroidMeasure for MultilineMeasure {
        fn measure(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            line_height: f32,
            _tabular_nums: bool,
            max_width: f32,
        ) -> Metrics {
            let lh = if line_height > 0.0 {
                line_height
            } else {
                font_size * 1.25
            };
            let char_w = 10.0f32;
            let mut total_lines = 0usize;
            let mut widest = 0.0f32;
            for raw_line in text.split('\n') {
                let visible = raw_line.chars().filter(|&c| c != '\u{200b}').count();
                let line_w = visible as f32 * char_w;
                if max_width.is_finite() && max_width > 0.0 && line_w > max_width {
                    let per_line = (max_width / char_w).floor().max(1.0) as usize;
                    let wrapped = visible.div_ceil(per_line).max(1);
                    total_lines += wrapped;
                    widest = widest.max(max_width);
                } else {
                    total_lines += 1;
                    widest = widest.max(line_w);
                }
            }
            let lines = total_lines.max(1) as f32;
            Metrics {
                width: widest,
                height: lines * lh,
                baseline: (font_size * 0.8).min(lh),
            }
        }
    }

    fn vp(width: f32) -> Viewport {
        Viewport {
            width,
            height: 800.0,
            font: 16.0,
        }
    }

    #[test]
    fn growing_textarea_measures_grows_clamps_shrinks_and_projects_insets_on_android_wire() {
        let src = r#"component App:
  state draft = ""
  state padded = true
  action edit(v: string):
    draft = v
  action clear:
    draft = ""
  action togglePad:
    padded = !padded
  view:
    column width="100%" align-items="flex-start":
      textarea testId="composer" aria-label="Composer"
        field-sizing="content"
        value=draft
        input=edit
        placeholder="Write..."
        width="100%"
        box-sizing="border-box"
        flex="none"
        border-width=0
        font-size=16
        line-height="20px"
        padding-top=(padded ? 3 : 0)
        padding-right=(padded ? 8 : 0)
        padding-bottom=(padded ? 7 : 0)
        padding-left=(padded ? 8 : 0)
        min-height=30
        max-height=90
      text "Footer" testId="footer"
      textarea testId="fixed" aria-label="Fixed" rows=3 width="100%" value=draft input=edit
      button "Clear" testId="clear" press=clear
      button "Pad" testId="pad" press=togglePad
"#;
        let plan = contract::compile(src)
            .expect("compile growing composer")
            .encode();
        let mut session = Session::boot(
            &plan,
            1,
            vp(116.0),
            SafeAreaInsets::default(),
            MultilineMeasure,
        )
        .expect("boot growing composer on Android");
        let mut mirror = Mirror::default();
        mirror.apply(&session.take_and_acknowledge_delta().expect("initial delta"));

        let composer = mirror.by_test_id("composer").expect("composer mounted");
        let footer = mirror.by_test_id("footer").expect("footer mounted");
        let fixed = mirror.by_test_id("fixed").expect("fixed textarea mounted");
        let clear_btn = mirror.by_test_id("clear").expect("clear button");
        let pad_btn = mirror.by_test_id("pad").expect("pad button");

        // 1. Single-line initial height: 1 line (20) + vertical padding (3 + 7) = 30.
        //    CONTENT_SIZING_BIT set on composer, absent on fixed textarea; EXFI carries [3, 8, 7, 8].
        let check_composer_wire = |m: &Mirror| -> Result<(), String> {
            let hints = m.nodes[&composer]
                .field_hints
                .ok_or("composer missing FieldHints")?;
            if !hints.content_sizing {
                return Err("composer missing CONTENT_SIZING_BIT".into());
            }
            let fixed_hints = m.nodes[&fixed]
                .field_hints
                .ok_or("fixed textarea missing FieldHints")?;
            if fixed_hints.content_sizing {
                return Err("fixed textarea must not set CONTENT_SIZING_BIT".into());
            }
            if m.field_insets.contains_key(&fixed) {
                return Err("fixed textarea must not emit EXFI FieldInsets".into());
            }
            Ok(())
        };
        check_composer_wire(&mirror).unwrap();
        assert_eq!(
            mirror.nodes[&composer].frame[3], 30.0,
            "1-line initial height"
        );
        assert_eq!(
            mirror.nodes[&footer].frame[1], 30.0,
            "sibling placed below 1-line composer"
        );
        assert_eq!(
            mirror.field_insets.get(&composer).copied(),
            Some([3.0, 8.0, 7.0, 8.0]),
            "asymmetric FieldInsets carried in EXFI tail"
        );

        // W1 negative control: clearing CONTENT_SIZING_BIT fails wire check.
        let mut seeded = mirror.clone();
        seeded
            .nodes
            .get_mut(&composer)
            .unwrap()
            .field_hints
            .as_mut()
            .unwrap()
            .content_sizing = false;
        assert!(check_composer_wire(&seeded)
            .unwrap_err()
            .contains("CONTENT_SIZING_BIT"));

        // 2. Multiline growth: 3 lines -> 3 * 20 + 10 = 70, sibling shifts down in same revision.
        let gen = mirror.nodes[&composer].generation;
        assert!(session.text(mirror.revision, composer, gen, "one\ntwo\nthree".into(), 10));
        mirror.apply(&session.take_and_acknowledge_delta().expect("3-line delta"));
        assert_eq!(mirror.nodes[&composer].frame[3], 70.0, "3-line height");
        assert_eq!(mirror.nodes[&footer].frame[1], 70.0, "sibling shifts to 70");

        // 3. Trailing newline reserves a caret line: "one\n" -> 2 lines = 50.
        assert!(session.text(mirror.revision, composer, gen, "one\n".into(), 15));
        mirror.apply(
            &session
                .take_and_acknowledge_delta()
                .expect("trailing newline delta"),
        );
        assert_eq!(
            mirror.nodes[&composer].frame[3], 50.0,
            "trailing newline caret line"
        );
        assert_eq!(mirror.nodes[&footer].frame[1], 50.0);

        // 4. Soft wrap at offered inner width (116 - 16 = 100 dp -> 10 chars/line):
        //    25 chars wraps to 3 lines -> 3 * 20 + 10 = 70; narrowing to 66 dp (inner 50 dp -> 5 chars/line)
        //    wraps to 5 lines -> clamped at max-height = 90!
        assert!(session.text(
            mirror.revision,
            composer,
            gen,
            "abcdefghijklmnopqrstuvwxy".into(),
            20
        ));
        mirror.apply(
            &session
                .take_and_acknowledge_delta()
                .expect("soft-wrap delta"),
        );
        assert_eq!(
            mirror.nodes[&composer].frame[3], 70.0,
            "25 chars at 100dp inner -> 3 lines"
        );

        // 5. Explicit 6-line paste clamps at max-height = 90 (internal scroll takes over in GrowingEditText).
        assert!(session.text(
            mirror.revision,
            composer,
            gen,
            "1\n2\n3\n4\n5\n6".into(),
            30
        ));
        mirror.apply(&session.take_and_acknowledge_delta().expect("clamped delta"));
        assert_eq!(
            mirror.nodes[&composer].frame[3], 90.0,
            "clamped at max-height=90"
        );
        assert_eq!(
            mirror.nodes[&footer].frame[1], 90.0,
            "sibling stops at max-height"
        );

        // 6. Programmatic clear (Send) shrinks back to 1-line height = 30 and pulls sibling back up.
        let clear_gen = mirror.nodes[&clear_btn].generation;
        assert!(session.press(mirror.revision, clear_btn, clear_gen, 40));
        mirror.apply(&session.take_and_acknowledge_delta().expect("clear delta"));
        assert_eq!(mirror.nodes[&composer].text, "");
        assert_eq!(
            mirror.nodes[&composer].frame[3], 30.0,
            "shrunk back to 1 line on clear"
        );
        assert_eq!(
            mirror.nodes[&footer].frame[1], 30.0,
            "sibling returns to 30"
        );

        // 7. Dynamic width change invalidates wrap for identical text:
        //    12 chars fits on 2 lines at 100dp inner (50), and wraps to 3 lines at 66dp viewport (inner 50 -> 70).
        assert!(session.text(mirror.revision, composer, gen, "123456789012".into(), 50));
        mirror.apply(&session.take_and_acknowledge_delta().expect("12-char delta"));
        assert_eq!(
            mirror.nodes[&composer].frame[3], 50.0,
            "12 chars at 100dp inner -> 2 lines"
        );
        let _ = session.resize(vp(66.0), SafeAreaInsets::default(), 60);
        mirror.apply(&session.take_and_acknowledge_delta().expect("resize delta"));
        assert_eq!(
            mirror.nodes[&composer].frame[3], 70.0,
            "narrowing viewport re-wraps identical text to 3 lines"
        );

        // 8. Removing padding clears EXFI FieldInsets row and widens inner width from 50 to 66 dp
        //    (6 chars/line -> 12 chars fit on 2 lines -> 2 * 20 = 40).
        let pad_gen = mirror.nodes[&pad_btn].generation;
        assert!(session.press(mirror.revision, pad_btn, pad_gen, 70));
        mirror.apply(
            &session
                .take_and_acknowledge_delta()
                .expect("zero-pad delta"),
        );
        assert_eq!(
            mirror.field_insets.get(&composer),
            None,
            "zeroed padding removes EXFI FieldInsets row"
        );
        assert_eq!(
            mirror.nodes[&composer].frame[3], 40.0,
            "2 lines with zero padding = 40"
        );
    }

    #[test]
    fn growing_textarea_enforces_min_height_floor_above_one_line_and_removes_exfi_on_unmount() {
        let src = r#"component App:
  state draft = ""
  state shown = true
  action edit(v: string):
    draft = v
  action clear:
    draft = ""
  action hide:
    shown = false
  view:
    column width="100%" align-items="flex-start":
      if shown:
        textarea testId="composer" aria-label="Composer"
          field-sizing="content"
          value=draft
          input=edit
          width="100%"
          box-sizing="border-box"
          flex="none"
          border-width=0
          font-size=16
          line-height="20px"
          padding-top=3
          padding-right=8
          padding-bottom=7
          padding-left=8
          min-height=54
          max-height=90
      text "Footer" testId="footer"
      button "Clear" testId="clear" press=clear
      button "Hide" testId="hide" press=hide
"#;
        let plan = contract::compile(src)
            .expect("compile min-height + unmount composer")
            .encode();
        let mut session = Session::boot(
            &plan,
            1,
            vp(116.0),
            SafeAreaInsets::default(),
            MultilineMeasure,
        )
        .expect("boot min-height composer");
        let mut mirror = Mirror::default();
        mirror.apply(&session.take_and_acknowledge_delta().expect("initial delta"));

        let composer = mirror.by_test_id("composer").expect("composer mounted");
        let footer = mirror.by_test_id("footer").expect("footer mounted");
        let clear_btn = mirror.by_test_id("clear").expect("clear button");
        let hide_btn = mirror.by_test_id("hide").expect("hide button");

        // Natural 1-line height is 20 + 3 + 7 = 30, strictly below min-height = 54.
        assert_eq!(
            mirror.nodes[&composer].frame[3], 54.0,
            "min-height floor strictly > 1-line height holds at initial mount"
        );
        assert_eq!(mirror.nodes[&footer].frame[1], 54.0);
        assert_eq!(
            mirror.field_insets.get(&composer).copied(),
            Some([3.0, 8.0, 7.0, 8.0]),
            "mounted composer carries EXFI FieldInsets"
        );

        // 3 lines (3 * 20 + 10 = 70) grows past min-height = 54.
        let gen = mirror.nodes[&composer].generation;
        assert!(session.text(mirror.revision, composer, gen, "a\nb\nc".into(), 10));
        mirror.apply(&session.take_and_acknowledge_delta().expect("3-line delta"));
        assert_eq!(mirror.nodes[&composer].frame[3], 70.0);
        assert_eq!(mirror.nodes[&footer].frame[1], 70.0);

        // Clearing returns to the min-height floor (54), not the smaller 1-line height (30).
        let clear_gen = mirror.nodes[&clear_btn].generation;
        assert!(session.press(mirror.revision, clear_btn, clear_gen, 20));
        mirror.apply(&session.take_and_acknowledge_delta().expect("clear delta"));
        assert_eq!(
            mirror.nodes[&composer].frame[3], 54.0,
            "clear shrinks back to min-height floor 54"
        );
        assert_eq!(mirror.nodes[&footer].frame[1], 54.0);

        // Unmounting the growing textarea emits an explicit EXFI removal in the delta
        // before node-removal cleanup runs on the mirror.
        let hide_gen = mirror.nodes[&hide_btn].generation;
        assert!(session.press(mirror.revision, hide_btn, hide_gen, 30));
        let unmount_delta = session.take_and_acknowledge_delta().expect("unmount delta");
        let magic = exact_android::fields::FIELD_INSETS_TAIL_MAGIC.to_le_bytes();
        let exfi_offset = unmount_delta
            .windows(4)
            .rposition(|w| w == magic)
            .expect("unmount delta must carry EXFI tail");
        let (exfi_tail, consumed) =
            exact_android::fields::decode_field_insets_tail_prefix(&unmount_delta[exfi_offset..])
                .expect("valid EXFI tail on unmount");
        assert_eq!(exfi_offset + consumed, unmount_delta.len());
        assert!(!exfi_tail.whole, "unmount EXFI tail should be incremental");
        assert_eq!(
            exfi_tail.removals,
            vec![composer],
            "unmount EXFI tail must explicitly remove the unmounted composer"
        );
        assert!(exfi_tail.upserts.is_empty());
        mirror.apply(&unmount_delta);
        assert!(mirror.by_test_id("composer").is_none());
        assert_eq!(
            mirror.field_insets.get(&composer),
            None,
            "unmounting growing textarea removes EXFI FieldInsets"
        );
        assert_eq!(mirror.nodes[&footer].frame[1], 0.0);
    }
}
