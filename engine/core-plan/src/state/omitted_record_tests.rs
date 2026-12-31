//! An action may leave out the record that an event offers (`contract_types::event_record`).
use super::*;
use contract_syntax::typed_event;
use std::collections::BTreeSet;

/// Elements with the control that types their payloads, and the events that each one sends.
const ELEMENTS: &[(&str, Option<&str>, &str)] = &[
    (
        r#"column testId="target" EVENT"#,
        None,
        "pointerdown pointerdowncapture pointerup pointercancel pointermove contextmenu dblclick \
         panrelease hover wheel drop dragenter dragover dragleave keydown keycapture keyup copy \
         cut paste focus blur focusin focusout resize intersect midimessage",
    ),
    (
        r#"scroll height=80 scroll-snap-type="y mandatory" testId="target" EVENT"#,
        None,
        "scroll scrolldragend scrollsnapchange",
    ),
    (r#"button "Go" testId="target" EVENT"#, None, "press"),
    (
        r#"button "Go" -exact-menu="selection" testId="target" EVENT"#,
        Some("selection"),
        "press",
    ),
    ("details open=true testId=\"target\" EVENT\n        summary \"a\"",
        None,
        "toggle",
    ),
    (
        r#"input value="" aria-label="Name" testId="target" EVENT"#,
        Some("field"),
        "input change beforeinput selectionchange compositionstart compositionend",
    ),
    (r#"text "a" testId="target" EVENT"#, None, "selectionchange"),
    (
        r#"text "[Sam](who:1)" markup="markdown" atoms="who" atomFaces=[] testId="target" EVENT"#,
        None,
        "atompress",
    ),
    (
        r#"link "a" href="/" draggable=true dataTransfer=DataTransfer(text="a") testId="target" EVENT"#,
        None,
        "dragend",
    ),
    (
        "list id=\"rows\" virtualized=true height=200 testId=\"target\" EVENT\n        for row in [\"b\"] key=row\n          text \"a\"",
        None,
        "reorderdrop",
    ),
    (
        r#"image "https://example.com/a.png" alt="a" testId="target" EVENT"#,
        Some("image"),
        "load",
    ),
    (r#"canvas testId="target" EVENT"#, None, "capture"),
    (
        r#"iframe src="https://example.com" title="a" testId="target" EVENT"#,
        Some("iframe"),
        "navigate currententrychange navigatesuccess navigateerror newwindow download \
         userpromptopened capture",
    ),
    (
        r#"iframe src="https://example.com" title="a" messageOrigins="https://example.com" testId="target" EVENT"#,
        Some("iframe origins"),
        "message",
    ),
    (
        r#"audio src="https://example.com/a.mp3" metadata=MediaMetadata(title="a", artist="", album="", artwork="") testId="target" EVENT"#,
        None,
        "seekbackward seekforward seekto previoustrack nexttrack stop",
    ),
];

/// The root sends these.
const ROOT: &str = "keyboardgeometrychange historyswipe";

/// The parameters that the action must take for the event's own values, and what a caller could
/// bind to each.
fn required(event: &str, control: Option<&str>) -> (String, String, Vec<Value>) {
    let (mut params, mut bound, mut values) = (Vec::new(), Vec::new(), Vec::new());
    for (name, ty) in contract_types::handler_parameters(event, control) {
        let (ty, literal, value) = match ty {
            "string" => ("string", "\"a\"", Value::str("a")),
            "number" => ("number", "1", Value::Number(1.)),
            "bool" => ("bool", "true", Value::Bool(true)),
            "option<string>" => ("string?", "none", Value::NONE),
            _ => panic!("{event}: {ty}"),
        };
        params.push(format!("{name}: {ty}"));
        bound.push(literal);
        values.push(value);
    }
    if params.is_empty() {
        return (String::new(), String::new(), values);
    }
    let list = |items: String| format!("({items})");
    (list(params.join(", ")), list(bound.join(", ")), values)
}

fn compile(params: &str, view: &str) -> exact_plan::Plan {
    let source = format!(
        "atom who link=\"who:\"\ncomponent App\n  state heard = 0\n  action act{params}\n    heard = heard + 1\n  view\n    {view}\n"
    );
    contract::compile(&source).unwrap_or_else(|e| panic!("{source}{e:?}"))
}

/// A session that hears `kind`. No single host admits every event, so the event takes the place
/// of an admitted `press`, whose bound arguments give the action its parameters.
fn listening(kind: EventKind, params: &str, bound: &str) -> Session {
    let mut plan = compile(
        params,
        &format!("button \"Go\" press=act{bound} testId=\"target\""),
    );
    let mut admitted = Admitted::<true, { u32::MAX }>::new(&plan, crate::tests::DYNAMIC).unwrap();
    let handler = &mut plan.handlers[0];
    handler.event = kind;
    handler.args.len = 0;
    admitted.plan = crate::PlanRef::new(plan);
    admitted
        .boot(1, Constraints::new(240 * 64, 480 * 64), "/", 0.)
        .unwrap()
}

#[test]
fn an_action_without_the_record_runs_for_every_event_that_has_one() {
    let mut seen = BTreeSet::new();
    let mut refused = Vec::new();
    let elements = ELEMENTS
        .iter()
        .map(|&(view, control, events)| (format!("main\n      {view}"), control, events));
    let root = r#"main navigationKey="home" EVENT"#.to_owned();
    for (view, control, events) in elements.chain([(root, None, ROOT)]) {
        for event in events.split_ascii_whitespace() {
            let name = typed_event(event, control);
            assert!(contract_types::event_record(name).is_some(), "{name}");
            seen.insert(name);
            let (params, bound, mut sent) = required(event, control);
            // The compiler accepts the action without the record.
            let plan = compile(&params, &view.replace("EVENT", &format!("{event}=act")));
            let [handler] = &plan.handlers[..] else {
                panic!("{name}: {} handlers", plan.handlers.len());
            };
            let kind = handler.event;
            sent.push(Value::record(Vec::new()));
            // A host sends a record alone as the payload, or after the event's other values.
            let payload = (sent.len() == 1).then(|| sent[0].clone());
            let mut deliver = |way, send: &dyn Fn(&mut Session, SlotId) -> Result<_, _>| {
                let mut session = listening(kind, &params, &bound);
                let target = session.target("target").unwrap();
                let result: Result<Vec<SlotsId>, ActionError> = send(&mut session, target);
                if session.slot(SlotsId(0)) != Some(&Value::Number(1.)) {
                    refused.push(format!("{name}, {way}: {result:?}"));
                }
            };
            if payload.is_some() {
                deliver("payload", &|s, id| {
                    s.dispatch_at(id, kind, payload.clone(), None)
                });
            }
            deliver("arguments", &|s, id| {
                s.dispatch_at_args(id, kind, &sent, None)
            });
        }
    }
    let controls = [
        "field",
        "selection",
        "reader",
        "image",
        "iframe",
        "iframe origins",
    ];
    let missing: Vec<_> = (contract_types::HANDLERS.iter())
        // An app writes `keydown`.
        .filter(|&&event| event != "key")
        .flat_map(|event| {
            let controls = controls.map(Some).into_iter().chain([None]);
            controls.map(move |control| typed_event(event, control))
        })
        .filter(|name| contract_types::event_record(name).is_some() && !seen.contains(name))
        .collect();
    assert!(missing.is_empty(), "no element above sends {missing:?}");
    assert!(refused.is_empty(), "{refused:#?}");
}
