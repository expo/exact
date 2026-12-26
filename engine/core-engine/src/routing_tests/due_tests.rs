#![cfg(exact_native)]

use super::*;
use exact_scene::NativeEvent::{self, *};

const DUE: &str = r#"routes nav
  home "/"
    edit "/edit" modal detents="medium"
component App
  state trace = "!"
  state blocked = false
  action act
    trace = trace + "A"
  action left
    trace = trace + "B"
  action cancel
    trace = trace + "C"
  action disable
    trace = trace + "T"
    blocked = true
  action edit
    trace = trace + "T"
    nav = push(nav, "/edit")
  task alarm mount
    after(5, DUE)
  view
    main navigationKey=`${top(nav).id}` width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}`
          if e.name == "home"
            button "Act" press=act testId="act"
            button "Due" press=DUE testId="due"
            input type="search" aria-label="Field" blur=left focus=act cancel=cancel disabled=blocked testId="field"
            text trace testId="trace"
"#;

/// Posts `kind` at `at`, with work due at 5 and the live clock at 10. `queued` posts the same
/// work as an earlier press instead. Returns the input's verdict and the trace of what ran.
fn deliver(work: &str, name: &str, kind: NativeEvent, at: f64, queued: bool) -> (Verdict, String) {
    let source = DUE.replace("DUE", work);
    let mut h = Host::new(&contract::compile(&source).unwrap());
    h.engine.set_captured_mode(true, true);
    h.engine.open("/").unwrap();
    h.apply(&Op::Present);
    let (node, due) = (h.node(name), h.node("due"));
    let target = Target::new(
        h.scene.header.revision,
        node,
        h.scene.item(node).unwrap().node.generation,
    );
    let shown = h.engine.shown_identity();
    if queued {
        let press = Event::Press { node: due };
        assert_eq!(h.engine.post_at(press, 1.), Verdict::Queued);
    } else {
        h.engine.live_clock(Box::new(|| 10.));
        assert_eq!(h.engine.armed_deadline().unwrap().time.at_ms, 5.);
    }
    let input = Event::Native {
        target,
        kind,
        request: 0,
        value: String::new(),
    };
    let posted = h
        .engine
        .post_shown_at(shown, target.revision, target.generation, input, at);
    assert_eq!(posted, Verdict::Queued);
    if queued {
        assert_eq!(h.engine.run(), Verdict::Accepted);
    }
    let verdict = h.engine.run();
    let session = h.engine.session.as_ref().unwrap();
    let trace = session.slot_by_name("trace").unwrap();
    (verdict, trace.as_str().unwrap().into())
}

#[test]
fn an_input_is_judged_after_the_work_due_before_it() {
    use Verdict::{Accepted, Dropped};
    for queued in [false, true] {
        // The page that the work opens covers the button.
        let covered = deliver("edit", "act", Activate, 6., queued);
        assert_eq!(covered, (Dropped, "!T".into()), "queued={queued}");
        for (kind, verdict, trace) in [
            (Focus, Dropped, "!T"),
            // The field was live when the person left it or cancelled the search.
            (Blur, Accepted, "!TB"),
            (RequestClose, Accepted, "!TC"),
        ] {
            let seen = deliver("disable", "field", kind, 6., queued);
            assert_eq!(seen, (verdict, trace.into()), "{kind:?} queued={queued}");
        }
    }
    // Work due after the input's arrival does not judge it.
    let before = deliver("edit", "act", Activate, 4., false);
    assert_eq!(before, (Accepted, "!A".into()));
}
