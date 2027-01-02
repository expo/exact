//! Queries and mutations that the app's Rust data crate answers.
use super::*;

#[test]
fn linked_names_follow_plan_order_and_a_mistyped_reply_spends_only_its_call() {
    use exact_engine_api::Verdict;
    use exact_plan::Value;
    let plan = contract::compile(
        r#"component App:
  resource a = greet() as shape string
  resource b = farewell() as shape string
  view:
    text `${a} / ${b}`
"#,
    )
    .unwrap()
    .encode();
    assert!(open_linked(&plan, &["greet", "farewell"])
        .err()
        .unwrap()
        .contains("sources differ"));
    let open = || open_linked(&plan, &["farewell", "greet"]).unwrap();
    let stale = open().take_source_calls(1).remove(0).capability;
    let mut session = open();
    let [first, second]: [_; 2] = session.take_source_calls(1).try_into().unwrap();
    assert_eq!(stale.ticket(), first.capability.ticket());
    assert_eq!(
        session.complete_source(&stale, Ok(Vec::new()), 2),
        Verdict::StaleGeneration
    );
    let mut answer = |call, value: Value| session.complete_source(call, Ok(value.to_bytes()), 2);
    assert_eq!(
        answer(&second.capability, Value::str("bye")),
        Verdict::Accepted
    );
    assert_eq!(
        answer(&first.capability, Value::Bool(true)),
        Verdict::ReplyRefused
    );
    assert_eq!(
        answer(&first.capability, Value::str("hi")),
        Verdict::Consumed
    );
    assert!(session.take_source_cancels().is_empty());
}

#[test]
fn changing_page_or_closing_stops_the_running_query() {
    use std::sync::{mpsc, Arc};
    use std::time::Duration;
    let plan = contract::compile(NOTES_CONTRACT).unwrap().encode();
    for close in [false, true] {
        let mut session = open_linked(&plan, &["summarizeNote"]).unwrap();
        let (started, entered) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let (report, live) = mpsc::channel();
        let mut pump = exact_android::query_worker(Arc::new(|| {}), move |_| {
            move |_, _, waits| {
                started.send(waits()).unwrap();
                paused.recv().unwrap();
                report.send(waits()).unwrap();
                exact_engine_api::Reply::Called(Ok(vec![]))
            }
        });
        pump(&mut session, 1);
        let timeout = Duration::from_secs(10);
        assert!(entered.recv_timeout(timeout).unwrap());
        if close {
            drop(pump);
        } else {
            session.take_and_acknowledge_delta();
            let (id, generation) = button_id_and_gen(session.snapshot());
            assert!(session.press(session.snapshot().header.revision, id, generation, 2));
            pump(&mut session, 3);
        }
        resume.send(()).unwrap();
        assert!(!live.recv_timeout(timeout).unwrap());
    }
}

#[test]
fn a_page_change_revokes_a_query_queued_behind_another_read() {
    use exact_engine_api::Reply;
    use exact_plan::Value;
    let plan = contract::compile(
        r#"component App:
  state page = 1
  action next:
    page = page + 1
  resource first = read(0) as shape string
  resource current = read(page) as shape string
  view:
    column:
      text `${first} / ${current}`
      button "Next" press=next
"#,
    )
    .unwrap()
    .encode();
    let mut session = open_linked(&plan, &["read"]).unwrap();
    // Hold the worker at the first wake until the owner has changed page.
    let (notify, wakes) = std::sync::mpsc::sync_channel(0);
    let mut pump = exact_android::query_worker(
        std::sync::Arc::new(move || {
            let _ = notify.send(());
        }),
        |_| {
            let mut count = 0;
            move |_, _, _| {
                count += 1;
                Reply::Called(Ok(Value::from(format!("read {count}")).to_bytes()))
            }
        },
    );
    pump(&mut session, 1);
    session.take_and_acknowledge_delta();
    let (button, generation) = button_id_and_gen(session.snapshot());
    assert!(session.press(session.snapshot().header.revision, button, generation, 2));
    for now in 3..=4 {
        wakes
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        pump(&mut session, now);
    }
    session.take_and_acknowledge_delta();
    let texts = scene_texts(session.snapshot());
    assert!(texts.iter().any(|s| s == "read 1 / read 2"), "{texts:?}");
}

#[test]
fn a_mutation_changes_the_source_that_answers_the_queries() {
    use exact_engine_api::Reply;
    use exact_plan::Value;
    let plan = contract::compile(
        r#"component App:
  resource line = line() as shape string
  mutation sent as shape bool refreshes line
  action send:
    send sent = write("hello")
  view:
    column:
      text line
      button "Send" press=send
"#,
    )
    .unwrap()
    .encode();
    let mut session = open_linked(&plan, &["line", "write"]).unwrap();
    let (notify, wakes) = std::sync::mpsc::channel();
    let mut pump =
        exact_android::query_worker(std::sync::Arc::new(move || drop(notify.send(()))), |_| {
            let mut line = Value::str("empty");
            move |source, args, _| {
                let value = match (source, Value::from_bytes(args).unwrap()) {
                    ("line", _) => line.clone(),
                    ("write", Value::List(args)) => {
                        line = args[0].clone();
                        Value::Bool(true)
                    }
                    other => panic!("unexpected call {other:?}"),
                };
                Reply::Called(Ok(value.to_bytes()))
            }
        });
    let mut now = 1;
    for expected in ["empty", "hello"] {
        if expected == "hello" {
            let (button, generation) = button_id_and_gen(session.snapshot());
            let revision = session.snapshot().header.revision;
            assert!(session.press(revision, button, generation, now));
        }
        loop {
            pump(&mut session, now);
            now += 1;
            session.take_and_acknowledge_delta();
            if scene_texts(session.snapshot()).contains(&expected.into()) {
                break;
            }
            wakes
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("an answer");
        }
    }
}

#[test]
fn a_source_streams_to_the_view_from_a_thread_of_its_own() {
    use exact_engine_api::Reply;
    use exact_plan::Value;
    use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
    use std::sync::Arc;
    let plan = contract::compile(
        r#"component App:
  resource latest = latest() as shape string
  view:
    text latest
"#,
    )
    .unwrap()
    .encode();
    let mut session = open_linked(&plan, &["latest"]).unwrap();
    let (notify, wakes) = std::sync::mpsc::channel();
    let mut pump = exact_android::query_worker(
        Arc::new(move || {
            let _ = notify.send(());
        }),
        |wake| {
            let latest = Arc::new(AtomicU64::new(0));
            let feed = latest.clone();
            let (read, reads) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                // A step waits until the one before was read, so a lost wake stops it.
                for (step, ()) in (1..=3).zip(reads) {
                    feed.store(step, SeqCst);
                    wake();
                }
            });
            move |_, _, _| {
                let step = latest.load(SeqCst);
                let _ = read.send(());
                Reply::Called(Ok(Value::from(format!("step {step}")).to_bytes()))
            }
        },
    );
    for now in 1.. {
        pump(&mut session, now);
        session.take_and_acknowledge_delta();
        if scene_texts(session.snapshot()).contains(&"step 3".into()) {
            break;
        }
        wakes
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("an answer or a wake");
    }
}

#[cfg(not(exact_query_files))]
#[test]
fn a_worker_answer_arrives_while_the_previous_screen_is_in_flight() {
    use exact_android::{query_worker, window::AndroidApp, BootInputs};
    use exact_engine_api::Reply;
    use exact_plan::Value;
    use std::sync::{mpsc, Arc};
    let plan = contract::compile(
        r#"routes nav:
  home "/"
  room "/room":
    when signedIn else redirect login
  login "/login"
component App:
  state signedIn = true
  resource title = banner() when top(nav).name == "login" as shape string else empty()
  view:
    text title
"#,
    )
    .unwrap();
    let (notify, wakes) = mpsc::channel();
    let inputs = BootInputs::default().with_linked_sources(
        (&["banner"], |wake| {
            Box::new(query_worker(wake, |_| {
                |_, _, _| Reply::Called(Ok(Value::from("Welcome").to_bytes()))
            }))
        }),
        Arc::new(move || notify.send(()).unwrap()),
    );
    let app = AndroidApp::from_bytes(&plan.encode()).unwrap();
    let mut session = Session::new_in_app_with_hook(
        &app,
        1,
        true,
        false,
        "/",
        None,
        inputs,
        viewport(),
        SafeAreaInsets::default(),
        FixedMeasure,
        || {},
        |_| Ok(()),
    )
    .unwrap();
    session.take_delta().unwrap();
    app.app.broadcast_fence(2, "/login".into());
    assert!(session.owner_wake(1));
    wakes
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    assert!(session.owner_wake(2));
    assert!(session.acknowledge_in_flight());
    session.take_and_acknowledge_delta().unwrap();
    assert_eq!(scene_texts(session.snapshot()), ["Welcome"]);
}
