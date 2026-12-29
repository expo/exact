//! A UIKit scene goes to the background and returns (LLP 1212.003 D3).
use super::*;

const SOURCE: &str = r#"type Page = { visibilityState: string, hasFocus: bool }
component App:
  state hides = 0
  resource page = exactPage() as shape Page
  action hid:
    hides = hides + 1
  task away when page.visibilityState == "hidden" key=page.visibilityState:
    change(hid)
  view:
    text `${page.visibilityState} ${page.hasFocus} ${hides}`
"#;

fn send(session: &mut Session, focused: bool, hidden: bool) -> i32 {
    let raw = (session as *mut Session).cast();
    let sent = unsafe { crate::page::exact_session_window_visibility(raw, focused, hidden) };
    assert!(sent >= 0, "{}", session.error);
    sent
}

fn text(session: &mut Session) -> String {
    let shown = presented(session);
    String::from_utf8(shown.utf8.clone()).unwrap()
}

#[test]
fn a_scene_in_the_background_hides_the_page_and_runs_its_tasks_before_suspension() {
    let plan = contract::compile(SOURCE).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 1, 390., 700., 17., Box::new(Measured)).unwrap();
    send(&mut session, false, false);
    session.engine().unwrap().open("/").unwrap();
    assert_eq!(text(&mut session), "visible false 0");
    for (focused, hidden, shown) in [
        (true, false, &["visible true 0"][..]),
        (false, false, &["visible false 0"]),
        // The change is due at once, so the host's next wake runs it before iOS suspends the app.
        (false, true, &["hidden false 0", "hidden false 1"]),
        (false, false, &["visible false 1"]),
    ] {
        assert_eq!(send(&mut session, focused, hidden), 1);
        assert_eq!(text(&mut session), shown[0]);
        for next in &shown[1..] {
            let engine = &mut session.engine().unwrap().engine;
            let arm = engine.armed_deadline().unwrap();
            assert_eq!(engine.post_deadline(arm, 0.), Verdict::Queued);
            assert!(session.run(), "{}", session.error);
            assert_eq!(text(&mut session), *next);
        }
        assert_eq!(send(&mut session, focused, hidden), 0, "nothing changed");
        assert!(session.take().is_none());
    }
}

#[test]
fn a_scene_launched_in_the_background_opens_hidden() {
    let plan = contract::compile(SOURCE).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 1, 390., 700., 17., Box::new(Measured)).unwrap();
    assert_eq!(send(&mut session, false, true), 0, "nothing to take yet");
    session.engine().unwrap().open("/").unwrap();
    assert!(text(&mut session).starts_with("hidden false"));
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_frame_reader_samples_visibility_changes_but_not_focus_changes() {
    let source = r#"type Frames = { updates: number, late: number }
component App:
  resource frames = exactFrames() as shape Frames
  view:
    text `${frames.late} of ${frames.updates}`
"#;
    let plan = contract::compile(source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 1, 390., 700., 17., Box::new(Measured)).unwrap();
    let loaded = session.engine().unwrap();
    let counter = loaded.engine.frame_counts().unwrap();
    loaded.open("/").unwrap();
    assert_eq!(text(&mut session), "0 of 0");
    counter.add(4, 1);
    assert_eq!(send(&mut session, false, false), 0);
    assert!(session.take().is_none());
    assert_eq!(send(&mut session, false, true), 1);
    assert_eq!(text(&mut session), "1 of 4");
    counter.add(2, 0);
    assert_eq!(send(&mut session, false, false), 1);
    assert_eq!(text(&mut session), "1 of 6");
    assert_eq!(send(&mut session, false, true), 0);
    counter.add(1, 1);
    assert_eq!(send(&mut session, true, false), 1);
    assert_eq!(text(&mut session), "2 of 7");
}
