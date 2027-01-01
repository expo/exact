use super::*;

#[test]
fn rejected_value_cancels_once_and_reset_forgets_a_closed_worker() {
    intercept(false);
}

#[test]
fn failed_pull_closes_the_worker() {
    intercept(true);
}

fn reader() -> Vec<u8> {
    use exact_js_ibex_compile::compile_module;
    compile_module(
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
    .unwrap()
    .bytes
}

fn waiting_session(code: Vec<u8>) -> (Session, ActorNetwork) {
    use exact_engine_api::{SafeAreaInsets, Viewport};
    let plan = contract::compile(
        r#"
component App:
  resource line = notes() as shape string else empty()
  view:
    text line
"#,
    )
    .unwrap();
    let session = Session::boot_with_inputs(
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
    (session, network)
}

#[test]
fn failure_to_start_wakes_the_owner_of_a_boot_call() {
    let (mut session, network) = waiting_session(reader());
    #[cfg(exact_app_library)]
    session.install_no_app_libraries(0);
    let actor = session.data_actor.as_mut().unwrap();
    let (tx, rx) = mpsc::channel();
    let host = actor.host.insert(Host {
        network,
        wake: Arc::new(move || tx.send(()).unwrap()),
        posted: Arc::default(),
    });
    let worker = actor.worker.as_mut().unwrap();
    assert_eq!(worker.pending.len(), 1);
    worker.start(host, |_, _| Err(std::io::ErrorKind::WouldBlock.into()));
    assert_eq!(rx.try_recv(), Ok(()));
    assert!(session.wake_data_actor(1));
    assert!(session.data_actor.as_ref().unwrap().worker.is_none());
}

fn intercept(disconnect: bool) {
    let (mut session, network) = waiting_session(reader());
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

#[cfg(exact_app_secrets)]
#[test]
fn actor_keeps_only_granted_secrets() {
    use exact_js_ibex_compile::{compile_bundle, BundleInput};
    let dir = tempfile::tempdir().unwrap();
    // The Android store calls the Keystore through this boundary.
    crate::kept_secrets::install(
        dir.path().into(),
        Arc::new(|_, _, bytes| Ok(Some(bytes.to_vec()))),
    );
    let source = r#"import { read, write, remove } from "exact:secrets";
async function notes() {
  await write("notes.token", "saved");
  const saved = await read("notes.token");
  await remove("notes.token");
  if (saved !== "saved" || await read("notes.token") !== null) return "wrong token";
  try { await read("other.token"); return "wrong grant"; }
  catch (error) { return error.code; }
}
export { notes };"#;
    let range = source.find("export {").unwrap()..source.len();
    let names = [("notes".into(), "notes".into())];
    let input = BundleInput::admit(source, range.clone(), &names)
        .unwrap()
        .with_secrets();
    let module = compile_bundle("app.bundle.mjs", &input, Some(range))
        .unwrap()
        .with_secret_grants(&["secret.keep notes.token".into()])
        .confined_actor();
    let (mut session, network) = waiting_session(module.bytes);
    session.install_data_actor(network, Arc::new(|| {}), 0);
    let worker = session
        .data_actor
        .as_ref()
        .unwrap()
        .worker
        .as_ref()
        .unwrap();
    let mut batch = worker.events.recv_timeout(Duration::from_secs(10)).unwrap();
    let Some(Event::Answer(_, reply)) = batch.pop() else {
        panic!("expected a reply")
    };
    assert_eq!(
        reply,
        Reply::Called(Ok(exact_plan::Value::str("CAP_DENIED").to_bytes()))
    );
}
