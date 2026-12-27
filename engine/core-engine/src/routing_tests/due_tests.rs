#![cfg(exact_native)]

use super::*;
use exact_scene::NativeEvent::{self, *};

const DUE: &str = r#"routes nav
  home "/"
    edit "/edit" modal detents="medium"
component App
  state trace = "!"
  state blocked = false
  state hidden = false
  action act
    trace = trace + "A"
  action typed(key: string)
    trace = trace + "K"
  action check(on: bool)
    trace = trace + "K"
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
  action fail
    nav = go(nav, "/edit?a=1&a=2")
  action veil
    trace = trace + "T"
    hidden = true
  task alarm mount
    after(5, DUE)
  view
    main navigationKey=`${top(nav).id}` width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}`
          if e.name == "home"
            button "Act" press=act testId="act"
            button "Due" press=DUE testId="due"
            button "Off" press=act disabled=true testId="off"
            column inert=hidden
              input type="search" aria-label="Field" blur=left focus=act keydown=typed cancel=cancel disabled=blocked testId="field"
              input type="checkbox" aria-label="Check" change=check testId="check"
              input submit=act aria-label="Name" testId="name"
              dialog id="ask" close=left testId="ask"
                text "Ask"
            text trace testId="trace"
"#;

/// Posts an input at `at`, with work due at 5 and the live clock at 10. `queued` posts the same
/// work as an earlier press instead. Returns the input's verdict and the trace of what ran.
fn deliver(
    work: &str,
    name: &str,
    input: impl FnOnce(Target) -> Event,
    at: f64,
    queued: bool,
) -> (Verdict, String) {
    let source = DUE.replace("DUE", work);
    let mut h = Host::new(&contract::compile(&source).unwrap());
    h.engine.install_field_submit();
    h.engine.install_key_receiver();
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
    let input = input(target);
    let posted = h
        .engine
        .post_shown_at(shown, target.revision, target.generation, input, at);
    assert_eq!(posted, Verdict::Queued);
    if queued {
        h.engine.run();
    }
    let verdict = h.engine.run();
    let session = h.engine.session.as_ref().unwrap();
    let trace = session.slot_by_name("trace").unwrap();
    (verdict, trace.as_str().unwrap().into())
}

fn native(kind: NativeEvent) -> impl FnOnce(Target) -> Event {
    let value = match kind {
        Key => "a\na\nfalse\nfalse",
        ControlChange => "true",
        _ => "",
    };
    move |target| Event::Native {
        target,
        kind,
        request: 0,
        value: value.into(),
    }
}

#[test]
fn an_input_is_judged_after_the_work_due_before_it() {
    use Verdict::{Accepted, Dropped};
    for queued in [false, true] {
        for (work, name, kind, verdict, trace) in [
            // The page that the work opens covers the control.
            ("edit", "act", Activate, Dropped, "!T"),
            ("edit", "field", Key, Dropped, "!T"),
            ("edit", "check", ControlChange, Dropped, "!T"),
            ("disable", "field", Focus, Dropped, "!T"),
            // The control was live when the person left it, cancelled the search or closed it.
            ("disable", "field", Blur, Accepted, "!TB"),
            ("disable", "field", RequestClose, Accepted, "!TC"),
            ("edit", "field", Blur, Accepted, "!TB"),
            ("edit", "field", RequestClose, Accepted, "!TC"),
            ("edit", "ask", Close, Accepted, "!TB"),
            // An inert field reports nothing.
            ("veil", "field", Blur, Dropped, "!T"),
        ] {
            let seen = deliver(work, name, native(kind), 6., queued);
            let case = format!("{work} {name} {kind:?} queued={queued}");
            assert_eq!(seen, (verdict, trace.into()), "{case}");
        }
        let submit = |target| Event::Submit { target };
        let seen = deliver("edit", "name", submit, 6., queued);
        assert_eq!(seen, (Dropped, "!T".into()), "submit queued={queued}");
    }
    // Work due after the input's arrival does not judge it.
    let before = deliver("edit", "act", native(Activate), 4., false);
    assert_eq!(before, (Accepted, "!A".into()));
}

#[test]
fn a_dropped_input_reports_the_failure_of_the_work_due_before_it() {
    let failed = (Verdict::CommitRefused, "!".to_string());
    let press = |target: Target| Event::Press { node: target.node };
    assert_eq!(deliver("fail", "off", native(Activate), 6., false), failed);
    assert_eq!(deliver("fail", "off", press, 6., false), failed);
}
