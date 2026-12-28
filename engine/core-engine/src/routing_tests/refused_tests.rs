#![cfg(exact_native)]

use super::*;
use exact_scene::NativeEvent::{self, *};

const CONTROLS: &str = r#"component App
  state trace = "!"
  state turns = 0
  state mode = 0
  action next
    turns = turns + 1
  action swap
    mode = mode + 1
  action more
    showModal("other")
  action heard(name: string)
    trace = trace + name
  action typed(value: string)
    trace = trace + "I"
  action check(on: bool)
    trace = trace + "I"
  view
    column
      button "Next" press=next testId="next"
      button "Swap" press=swap testId="swap"
      button "More" press=more testId="more"
      text `${turns}`
      if mode == 0
        button "Act" press=heard("A") testId="act"
        input type="checkbox" aria-label="Check" change=check testId="check"
        input type="search" aria-label="Field" input=typed focus=heard("F") blur=heard("B") cancel=heard("C") keydown=typed submit=heard("S") testId="field"
        dialog id="ask" close=heard("D") cancel=heard("C") testId="ask"
          text "Ask"
      if mode == 1
        button "Act" press=heard("a") testId="act"
        input type="checkbox" aria-label="Check" change=check testId="check"
        input type="search" aria-label="Field" blur=heard("b") cancel=heard("c") testId="field"
        dialog id="ask" close=heard("d") cancel=heard("c") testId="ask"
          text "Ask"
      dialog id="other" testId="other"
        text "Other"
"#;

fn controls() -> Host {
    let mut h = Host::new(&contract::compile(CONTROLS).unwrap());
    assert!(h.engine.select_dialog_commands().unwrap());
    h.engine.install_field_submit();
    h.engine.install_field_policy();
    h.engine.install_key_receiver();
    h.engine.open("/").unwrap();
    h.apply(&Op::Present);
    h
}

fn target(h: &mut Host, name: &str) -> Target {
    let node = h.node(name);
    let generation = h.scene.item(node).unwrap().node.generation;
    Target::new(h.scene.header.revision, node, generation)
}

fn native(kind: NativeEvent) -> impl Fn(Target) -> Event {
    move |target| Event::Native {
        target,
        kind,
        request: 7,
        value: match kind {
            Key => "a\na\nfalse\nfalse".into(),
            ControlChange => "true".into(),
            _ => String::new(),
        },
    }
}

fn post(h: &mut Host, target: Target, input: Event) {
    let shown = h.engine.shown_identity();
    let posted = h
        .engine
        .post_shown(shown, target.revision, target.generation, input);
    assert_eq!(posted, Verdict::Queued);
}

fn trace(h: &Host) -> String {
    let trace = h.engine.session.as_ref().unwrap().slot_by_name("trace");
    trace.unwrap().as_str().unwrap().into()
}

type Input = Box<dyn Fn(Target) -> Event>;

#[test]
fn a_control_of_a_refused_frame_hears_nothing_after_the_next_frame() {
    let press = |t: Target| Event::Press { node: t.node };
    let text = |t: Target| Event::Text {
        node: t.node,
        text: "new".into(),
    };
    let submit = |target| Event::Submit { target };
    let cases: [(&str, Input, &str); 10] = [
        ("act", Box::new(press), "!A"),
        ("act", Box::new(native(Activate)), "!A"),
        ("check", Box::new(native(ControlChange)), "!I"),
        ("field", Box::new(text), "!I"),
        ("field", Box::new(submit), "!S"),
        ("field", Box::new(native(Focus)), "!F"),
        ("field", Box::new(native(Blur)), "!B"),
        ("field", Box::new(native(Key)), "!I"),
        ("field", Box::new(native(RequestClose)), "!C"),
        ("ask", Box::new(native(Close)), "!D"),
    ];
    for (index, (name, input, heard)) in cases.into_iter().enumerate() {
        let mut h = controls();
        let _ = h.engine.shown_identity();
        h.apply(&Op::Press("next"));
        let refused = h.engine.take_revision().unwrap().unwrap().header;
        let receipt = Acknowledgement::new(refused.session, refused.revision, refused.generation);
        assert_eq!(h.engine.refuse(receipt), Verdict::Accepted);
        h.apply(&Op::Present);
        let live = target(&mut h, name);
        let lost = Target::new(refused.revision, live.node, live.generation);
        assert!(lost.revision < live.revision);
        post(&mut h, lost, input(lost));
        post(&mut h, live, input(live));
        assert_eq!(h.engine.run(), Verdict::Dropped, "{index} {name}");
        assert_eq!(h.engine.run(), Verdict::Accepted, "{index} {name}");
        assert_eq!(trace(&h), heard, "{index} {name}");
    }
}

#[test]
fn a_queued_response_reaches_only_the_dialog_that_asked() {
    for (name, kind, heard) in [
        ("ask", RequestClose, "!c"),
        ("ask", Close, "!d"),
        ("field", RequestClose, "!c"),
    ] {
        let mut h = controls();
        let old = target(&mut h, name);
        let swap = target(&mut h, "swap");
        post(&mut h, swap, Event::Press { node: swap.node });
        post(&mut h, old, native(kind)(old));
        assert_eq!(h.engine.run(), Verdict::Accepted);
        assert_eq!(h.engine.run(), Verdict::Dropped, "{name} {kind:?}");
        h.apply(&Op::Present);
        let new = target(&mut h, name);
        assert_ne!((old.node, old.generation), (new.node, new.generation));
        // The old response arrives once more, now that a dialog can have its node again.
        post(&mut h, old, native(kind)(old));
        post(&mut h, new, native(kind)(new));
        assert_eq!(h.engine.run(), Verdict::Dropped, "{name} {kind:?}");
        assert_eq!(h.engine.run(), Verdict::Accepted, "{name} {kind:?}");
        assert_eq!(trace(&h), heard);
    }
}

#[test]
fn a_close_request_is_not_refused_by_the_opening_of_another_dialog() {
    use exact_engine_api::{DialogAction, DialogCommands};
    let mut h = controls();
    let (more, ask) = (target(&mut h, "more"), target(&mut h, "ask"));
    let other = h.node("other");
    h.engine.set_presented_dialogs(&[ask.node]);
    post(&mut h, more, Event::Press { node: more.node });
    post(&mut h, ask, native(RequestClose)(ask));
    assert_eq!(h.engine.run(), Verdict::Accepted);
    assert_eq!(h.engine.run(), Verdict::Accepted);
    let decision = h.engine.native_decision();
    assert_eq!((decision.request, decision.allowed), (7, 1));
    let frame = h.engine.take_revision().unwrap().unwrap().header;
    let receipt = Acknowledgement::new(frame.session, frame.revision, frame.generation);
    let commands = h.engine.acknowledge_dialogs(receipt).unwrap();
    let commands: Vec<_> = commands.iter().map(|c| (c.target, c.action)).collect();
    assert_eq!(commands, [(other, DialogAction::ShowModal)]);
}
