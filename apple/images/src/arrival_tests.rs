use super::*;
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

const SOURCE: &str = r#"component App
  state trace = ""
  state blocked = false
  action mark(name: string)
    trace = trace + name
  action tick
    trace = trace + "T"
  action block
    trace = trace + "X"
    blocked = true
  action typed(value: string)
    trace = trace + "I"
  action keyed(key: string)
    trace = trace + "K"
  task alarm mount
    after(5, tick)
  view
    column
      image "symbol:star"
      text `${trace}`
      button "A" press=mark("A") testId="a"
      button "B" press=mark("B") testId="b"
      button "Block" press=block testId="block"
      input type="search" aria-label="Field" input=typed keydown=keyed blur=mark("L") cancel=mark("C") disabled=blocked testId="field"
"#;

struct Clocked {
    session: ImageSession,
    shown: ShownIdentity,
    time: Rc<Cell<f64>>,
    /// Asking the engine for a node would run the inputs that wait in it.
    nodes: BTreeMap<String, Node>,
    /// Posts to the engine instead of the image session, as a host without images does.
    direct: bool,
}

impl Clocked {
    fn new(source: &str, direct: bool) -> Self {
        let plan = contract::compile(source).unwrap().encode();
        let mut session = test_session(&plan, |engine| {
            engine.install_field_policy();
            engine.install_key_receiver();
            engine.select_dialog_commands().unwrap();
        });
        session.publish();
        let shown = unsafe { *Box::from_raw(capture(&mut session)) };
        let time = Rc::new(Cell::new(0.));
        let read = time.clone();
        let names = source.split("testId=\"").skip(1);
        let nodes = names.map(|rest| {
            let name = rest.split('"').next().unwrap();
            (name.into(), session.test_target(name).node)
        });
        let nodes = nodes.collect();
        let engine = &mut session.base.engine().unwrap().engine;
        engine.live_clock(Box::new(move || read.get()));
        Self {
            session,
            shown,
            time,
            nodes,
            direct,
        }
    }

    fn engine(&mut self) -> &mut CoreEngine {
        &mut self.session.base.engine().unwrap().engine
    }

    fn target(&self, name: &str) -> Target {
        let (node, shown) = (self.nodes[name], self.session.images.producer.snapshot());
        let generation = shown.item(node).unwrap().node.generation;
        Target::new(shown.header.revision, node, generation)
    }

    fn post(&mut self, at: f64, name: &str, event: impl FnOnce(Target) -> Event) {
        self.time.set(at);
        let mut target = self.target(name);
        if self.direct {
            let shown = self.shown;
            target.revision = self.session.images.inner_revision(target.revision).unwrap();
            let posted =
                self.engine()
                    .post_shown(shown, target.revision, target.generation, event(target));
            return assert_eq!(posted, Verdict::Queued);
        }
        let raw = (&mut self.session as *mut ImageSession).cast();
        let mut queued = false;
        let shown = self.shown;
        let accepted = unsafe {
            match event(target) {
                Event::Press { .. } => exact_images_press(raw, &target, &shown, &mut queued),
                Event::Text { text, .. } => {
                    exact_images_text(raw, &target, &shown, text.as_ptr(), text.len(), &mut queued)
                }
                Event::Native { kind, value, .. } => exact_images_native(
                    raw,
                    &target,
                    &shown,
                    kind as u32,
                    0,
                    value.as_ptr(),
                    value.len(),
                    &mut queued,
                ),
                _ => unreachable!(),
            }
        };
        assert!(accepted && queued);
    }

    fn present(&mut self, open: &[Node]) {
        self.session.present_dialogs(open, &[]);
    }

    /// Runs every waiting input at `at` and returns what the actions did, in order.
    fn finish(&mut self, at: f64) -> String {
        self.time.set(at);
        self.session.drain(&mut false).unwrap();
        let trace = self.engine().state(&["trace".into()]).unwrap();
        trace[0].trim_matches('"').into()
    }
}

fn press(target: Target) -> Event {
    Event::Press { node: target.node }
}

fn native(kind: NativeEvent) -> impl FnOnce(Target) -> Event {
    move |target| Event::Native {
        target,
        kind,
        request: 0,
        value: String::new(),
    }
}

#[test]
fn a_waiting_input_keeps_its_arrival_among_timers_and_later_inputs() {
    for direct in [true, false] {
        // Each input runs once, on its side of the timer that is due at 5.
        let mut host = Clocked::new(SOURCE, direct);
        host.post(2., "a", press);
        host.post(3., "field", |t| Input::Key.event(t));
        host.post(4., "field", |t| Input::Text.event(t));
        host.post(7., "b", press);
        assert_eq!(host.finish(10.), "AKITB", "direct={direct}");

        // An input that goes straight to the engine while another waits runs after it.
        let mut host = Clocked::new(SOURCE, direct);
        host.post(2., "a", press);
        let node = host.target("b").node;
        host.time.set(7.);
        host.engine().post(Event::Press { node });
        assert_eq!(host.finish(10.), "ATB", "direct={direct}");
    }
}

#[test]
fn leaving_a_live_field_is_heard_after_an_earlier_press_disables_it() {
    for direct in [true, false] {
        for (kind, trace) in [
            (NativeEvent::Blur, "XL"),
            (NativeEvent::RequestClose, "XC"),
            (NativeEvent::Key, "X"),
        ] {
            let mut host = Clocked::new(SOURCE, direct);
            host.post(1., "block", press);
            if kind == NativeEvent::Key {
                host.post(2., "field", |t| Input::Key.event(t));
            } else {
                host.post(2., "field", native(kind));
            }
            assert_eq!(host.finish(3.), trace, "{kind:?} direct={direct}");
        }
    }
}

#[test]
fn a_press_is_dropped_when_a_due_timer_covers_its_button() {
    let source = r#"routes nav
  home "/"
    edit "/edit" modal detents="medium"
component App
  state trace = "!"
  action mark(name: string)
    trace = trace + name
  action cover
    trace = trace + "T"
    nav = push(nav, "/edit")
  task alarm mount
    after(5, cover)
  view
    main width="100%" height="100%"
      for e in stack(nav) key=e.id
        column navigationKey=`${e.id}`
          image "symbol:star"
          if e.name == "home"
            button "A" press=mark("A") testId="a"
"#;
    for direct in [true, false] {
        for (at, trace) in [(4., "!AT"), (6., "!T")] {
            let mut host = Clocked::new(source, direct);
            host.post(at, "a", press);
            host.finish(10.);
            if let Some(arm) = host.engine().armed_deadline() {
                host.engine().post_deadline(arm, 10.);
            }
            assert_eq!(host.finish(10.), trace, "at={at} direct={direct}");
        }
    }
}

#[test]
fn a_waiting_close_ends_only_its_own_opening_of_a_bound_dialog() {
    let source = r#"component App
  state trace = ""
  state item: string? = none
  action ask(name: string)
    item = some(name)
  action clear
    item = none
  action finish
    trace = trace + (match item { case some(name) => name, case none => "" })
  view
    column
      image "symbol:star"
      button "One" press=ask("1") testId="one"
      button "Two" press=ask("2") testId="two"
      button "None" press=clear testId="none"
      dialog bind=item id="ask" close=finish testId="ask"
        text "Ask"
"#;
    for direct in [true, false] {
        let mut host = Clocked::new(source, direct);
        let dialog = host.target("ask").node;
        host.post(1., "one", press);
        host.finish(1.);
        host.session.publish();
        host.present(&[dialog]);
        host.post(2., "none", press);
        host.post(2., "two", press);
        host.finish(2.);
        host.session.publish();
        // The host closes the first opening and presents the second before the close has run.
        host.present(&[]);
        host.post(3., "ask", native(NativeEvent::Close));
        host.present(&[dialog]);
        assert_eq!(host.finish(3.), "", "direct={direct}");
        host.present(&[]);
        host.post(4., "ask", native(NativeEvent::Close));
        assert_eq!(host.finish(4.), "2", "direct={direct}");
    }
}

#[test]
fn an_input_from_a_refused_image_frame_reaches_no_control() {
    for (name, input) in [
        ("a", press as fn(Target) -> Event),
        ("field", |t| Input::Text.event(t)),
        ("field", |t| Input::Key.event(t)),
    ] {
        let mut host = Clocked::new(SOURCE, false);
        host.post(1., "b", press);
        assert_eq!(host.finish(1.), "B");
        let revision = unsafe { *Box::from_raw(host.session.take(false).cast::<Revision>()) };
        let h = revision.header;
        // The input waits while the host refuses the frame that it came from.
        host.post(2., name, input);
        let lost = host.target(name);
        assert_eq!(lost.revision, h.revision);
        let ack = Acknowledgement::new(h.session, h.revision, h.generation);
        let engine = &mut host.session.base.engine().unwrap().engine;
        assert_eq!(host.session.images.refuse(engine, ack), Verdict::Accepted);
        host.session.publish();
        assert_eq!(host.finish(3.), "B", "{name}");
        host.post(4., name, input);
        assert_eq!(host.finish(4.).len(), 2, "{name}");
    }
}
