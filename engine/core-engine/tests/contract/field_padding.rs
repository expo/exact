use super::{find, host, Engine, Event, Verdict, VIEWPORT};
use exact_core_engine::{CoreEngine, TerminalCompanion};

/// A host uses its own margins for a field without a padding, so a written zero has to reach it.
/// An engine built without the insets of fields reports none, whatever the padding is.
#[test]
fn a_written_zero_padding_differs_from_none() {
    let plan = contract::compile(
        r#"style Tight:
  padding=0
component App:
  state tight = false
  action toggle:
    tight = !tight
  view:
    column:
      button "Tight" press=toggle testId="toggle"
      input aria-label="Plain" testId="plain"
      input aria-label="Zero" padding=0 testId="zero"
      input aria-label="Side" padding-left=0 testId="side"
      input aria-label="Wide" padding=12 testId="wide"
      textarea aria-label="Area" padding=0 testId="area"
      input aria-label="Later" class=(tight ? Tight : none) testId="later"
      column padding=0 testId="box":
        text "Label" padding=0 testId="label"
"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut engine = CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.open("/").unwrap();
    let mut shown: Option<TerminalCompanion> = None;
    for later in [false, true, false] {
        let taken = engine.take_revision_with_terminal(shown.as_ref()).unwrap();
        let (revision, companion) = taken.expect("the change reaches the host");
        let header = revision.header;
        let ack = exact_engine_api::Acknowledgement {
            session: header.session,
            generation: header.generation,
            revision: header.revision,
        };
        assert_eq!(engine.acknowledge(ack), Verdict::Accepted);
        let wide = find(&mut engine, "wide").unwrap();
        let wide = companion.insets.get(&wide).copied();
        let reported = cfg!(exact_native) || wide.is_some();
        assert_eq!(wide, reported.then_some([12.; 4]));
        for (id, zero) in [
            ("plain", false),
            ("zero", true),
            ("side", true),
            ("area", true),
            ("later", later),
            ("box", false),
            ("label", false),
        ] {
            let node = find(&mut engine, id).unwrap();
            let insets = companion.insets.get(&node).copied();
            assert_eq!(
                insets,
                (zero && reported).then_some([0.; 4]),
                "{id}, later: {later}"
            );
        }
        if !reported {
            return;
        }
        shown = Some(companion);
        let node = find(&mut engine, "toggle").unwrap();
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
    }
}
