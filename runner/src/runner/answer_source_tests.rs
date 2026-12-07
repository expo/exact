//! A delayed `answer source` fixture (`overrun.rs`'s wait).
use super::settlement::tests::{boot, plan, records, Data};
use exact_plan::{TypeKind, Value};

/// The resource stays pending until the clock reaches the delay, then answers
/// in the re-ask it scheduled.
#[test]
fn a_delayed_answer_source_answers_at_its_time() {
    let mut r = boot(
        plan(TypeKind::Number, None, false, false),
        Data::new(records(2)),
    );
    r.faults()
        .answer_source("rows", serde_json::json!([{ "value": 7 }]), 500)
        .unwrap();
    r.act("change", vec![Value::Number(1.)]).unwrap();
    let t0 = r.now_ms();
    assert!(r.resources[0].pending, "waiting on the fixture");
    assert_eq!(r.timer_due_ms(), Some(t0 + 500.));
    r.advance(t0 + 100.).unwrap();
    assert!(r.resources[0].pending, "not due yet");
    r.advance(t0 + 600.).unwrap();
    assert!(!r.resources[0].pending, "answered at its time");
    assert!(r.resources[0].failed_why.is_none());
}
