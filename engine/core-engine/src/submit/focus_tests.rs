use super::*;
use crate::failure_tests::{Host, Op};
use exact_scene::NativeEvent::{Blur, Focus};

#[test]
fn field_focus_bubbles_from_the_shown_target_in_order() {
    let plan = contract::compile(
        r#"component App
  state log = ""
  action note(tag: string)
    log = log + tag
  action visit(tag: string, e: FocusEvent)
    log = log + tag + e.target + match e.relatedTarget { case some(id) => id, case none => "-" }
  view
    column focusin=note("I") focusout=note("O")
      column focusin=visit("in") focusout=visit("out")
        input id="a" testId="first" aria-label="First"
        input id="b" testId="second" aria-label="Second" focus=note("F") blur=note("B")
      text log testId="log"
"#,
    )
    .unwrap();
    let mut host = Host::new(&plan);
    host.engine.open("/").unwrap();
    host.apply(&Op::Present);
    for (name, kind, expected) in [
        ("first", Focus, "ina-I"),
        ("first", Blur, "ina-Iouta-O"),
        ("second", Focus, "ina-Iouta-OFinb-I"),
        ("second", Blur, "ina-Iouta-OFinb-IBoutb-O"),
    ] {
        let node = host.node(name);
        let shown = host.scene.item(node).unwrap().node;
        let target = Target::new(host.scene.header.revision, node, shown.generation);
        let identity = host.engine.shown_identity();
        let mut stale = target;
        stale.generation += 1;
        for (target, verdict) in [(stale, Verdict::Dropped), (target, Verdict::Accepted)] {
            let event = Event::Native {
                target,
                kind,
                request: 0,
                value: String::new(),
            };
            assert_eq!(
                host.engine
                    .post_shown(identity, target.revision, target.generation, event),
                Verdict::Queued
            );
            assert_eq!(host.engine.run(), verdict);
        }
        host.apply(&Op::Present);
        let log = host.node("log");
        assert_eq!(
            host.engine.sync(Question::Text { node: log }).unwrap(),
            Answered::Texts(vec![expected.to_owned()])
        );
        let mask = flag::FIELDFOCUS | flag::FIELDBLUR;
        assert_eq!(shown.flags & mask, mask);
    }
}
