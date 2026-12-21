#[test]
fn a_later_press_cannot_hide_or_repeat_a_refusal() {
    use crate::{FixedMeasure, Session};
    use exact_engine_api::{Engine, Event, Verdict, Viewport};

    let plan = contract::compile(
        r#"component App:
  state taps = 0
  action fail:
    taps = taps / 0
  action add:
    taps = taps + 1
  view:
    main:
      button "Refuse" press=fail
      button "Add" press=add
      text `Taps ${taps}`
"#,
    )
    .unwrap();
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    let mut host = Session::boot(
        &plan.encode(),
        1,
        viewport,
        Default::default(),
        FixedMeasure,
    )
    .unwrap();
    host.take_and_acknowledge_delta().unwrap();
    let children = &host.snapshot().item(host.roots()[0]).unwrap().children;
    let (fail, add) = (children[0], children[1]);
    for node in [fail, add] {
        assert_eq!(host.engine.post(Event::Press { node }), Verdict::Queued);
    }
    assert_eq!(host.drain_engine(), Verdict::Accepted);
    let mut next = 0;
    let mut lines = Vec::new();
    host.engine
        .report_refusals(&mut next, |line| lines.push(line));
    host.pump_loader(1);
    assert_eq!(
        host.engine.post(Event::Press { node: fail }),
        Verdict::Queued
    );
    assert_eq!(host.drain_engine(), Verdict::CommitRefused);
    host.engine
        .report_refusals(&mut next, |line| lines.push(line));
    host.pump_loader(2);
    host.engine
        .report_refusals(&mut next, |line| lines.push(line));
    assert_eq!(lines.len(), 2);
    assert_ne!(lines[0], lines[1]);
    for line in lines {
        assert!(
            line.contains("CommitRefused. Action `fail`") && line.contains("NonFiniteValue"),
            "{line}"
        );
    }
}
