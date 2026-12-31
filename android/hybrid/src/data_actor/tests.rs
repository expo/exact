use super::*;

#[test]
fn rejected_value_cancels_once_and_reset_forgets_a_closed_worker() {
    intercept(false);
}

#[test]
fn failed_pull_closes_the_worker() {
    intercept(true);
}

fn reader_fixture() -> (exact_plan::Plan, Vec<u8>) {
    let plan = contract::compile(
        r#"
component App:
  resource line = notes() as shape string else empty()
  view:
    text line
"#,
    )
    .unwrap();
    let code = exact_js_ibex_compile::compile_module(
        "app.ts",
        r#"
export function notes() {
  return {
    next() { return {value: "row"}; },
    return() { throw Error("cleanup"); }
  };
}
"#,
    )
    .unwrap();
    (plan, code.bytes)
}

fn intercept(disconnect: bool) {
    use exact_engine_api::{SafeAreaInsets, Viewport};
    let (plan, code) = reader_fixture();
    let mut session = Session::boot_with_inputs(
        &plan.encode(),
        1,
        Viewport {
            width: 390.,
            height: 844.,
            font: 16.,
        },
        SafeAreaInsets::default(),
        crate::FixedMeasure,
        crate::BootInputs {
            ibc: Some(code),
            data_actor: Some(vec!["notes".into()]),
            ..Default::default()
        },
    )
    .unwrap();
    let network = ActorNetwork {
        http: Arc::new(|_, _, _| None),
        resolve: Arc::new(|_| Err("no names here".into())),
        sockets: Arc::new(|_| Err("no sockets here".into())),
        silence: Duration::from_secs(60),
    };
    session.install_data_actor(network, Arc::new(|| {}), 0);
    let actor = session.data_actor.as_mut().unwrap();
    let worker = actor.worker.as_mut().unwrap();
    let mut batch = worker.events.recv_timeout(Duration::from_secs(10)).unwrap();
    let Event::Read(id, ticket, ActorRead::Open) = batch.pop().unwrap() else {
        panic!("expected an iterator");
    };
    // Intercept the pulls and supply a malformed sample after the open.
    let (jobs, pulls) = mpsc::channel();
    worker.jobs = jobs;
    let (tx, events) = mpsc::channel();
    worker.events = events;
    tx.send(vec![Event::Read(id, ticket.clone(), ActorRead::Open)])
        .unwrap();
    if disconnect {
        drop(pulls);
        actor.drain(&mut session.engine);
        assert!(actor.worker.is_none());
        return;
    }
    actor.drain(&mut session.engine);
    assert!(matches!(pulls.try_recv(), Ok(Job::Pull(_, false))));
    tx.send(vec![Event::Read(id, ticket, ActorRead::Value(vec![]))])
        .unwrap();
    actor.drain(&mut session.engine);
    assert!(matches!(pulls.try_recv(), Ok(Job::Pull(_, true))));
    actor.drain(&mut session.engine);
    assert!(pulls.try_recv().is_err());

    drop(pulls);
    actor.worker.as_mut().unwrap().epoch ^= 1;
    assert!(actor.reset(&mut session.engine));
    assert!(actor.worker.is_none());
}
