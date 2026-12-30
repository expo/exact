use super::*;
use crate::entries::exact_images_clock_shown_text_with_capture;

/// Typing can go on while a slow turn holds the thread. The press that follows sees all of it.
#[test]
fn a_long_burst_of_typing_reaches_the_press_after_it() {
    let source = r#"component App:
  state draft = ""
  state first = ""
  state last = ""
  action keepFirst:
    first = draft
  action keepLast:
    last = draft
  view:
    column:
      image "symbol:star"
      input bind=draft testId="field" aria-label="Field"
      button "First" press=keepFirst testId="first"
      button "Last" press=keepLast testId="last"
"#;
    for selects in [false, true] {
        let plan = contract::compile(source).unwrap().encode();
        let mut session = test_session(&plan, |engine| engine.install_field_policy());
        session.publish();
        let shown = unsafe { *Box::from_raw(capture(&mut session)) };
        let [field, first, last] = ["field", "first", "last"].map(|n| session.test_target(n));
        let raw = (&mut session as *mut ImageSession).cast();
        let mut queued = false;
        let mut typed = String::new();
        let mut type_letters = |letters: &str, queued: &mut bool| {
            for letter in letters.chars() {
                typed.push(letter);
                let range = format!("{0} {0}", typed.len());
                let (text, len) = (typed.as_ptr(), typed.len());
                let kind = NativeEvent::SelectionChange as u32;
                assert!(
                    !selects
                        || unsafe {
                            let (range, len) = (range.as_ptr(), range.len());
                            exact_images_native(raw, &field, &shown, kind, 0, range, len, queued)
                        }
                );
                assert!(unsafe {
                    exact_images_clock_shown_text_with_capture(
                        raw, &field, &shown, text, len, false, queued,
                    )
                });
            }
        };
        type_letters("Café on the Green", &mut queued);
        assert!(unsafe { exact_images_press(raw, &first, &shown, &mut queued) });
        type_letters(" and the old mill road", &mut queued);
        assert!(unsafe { exact_images_press(raw, &last, &shown, &mut queued) });
        while !session.pending.is_empty() {
            assert!(unsafe { exact_images_run(raw) });
        }
        let engine = &session.base.engine().unwrap().engine;
        assert_eq!(
            engine.state(&["first".into(), "last".into()]).unwrap(),
            [
                r#""Café on the Green""#,
                r#""Café on the Green and the old mill road""#
            ],
            "with selections: {selects}"
        );
    }
}
