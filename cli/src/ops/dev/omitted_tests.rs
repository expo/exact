use super::super::{DevServer, InputWatch};
use super::*;
use std::{fs, path::Path, sync::mpsc, time::Duration};

const APP: &str = r#"component App:
  view:
    main:
      Card(busy=false)
component Card(busy: bool):
  view:
    column:
      if busy:
        text "Wait" aria-controls="absent"
      else:
        text "Ready"
"#;

fn app(source: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let manifest = r#"{"app":{"id":"com.example.omitted","name":"Omitted"}}"#;
    fs::write(root.join("app.json"), manifest).unwrap();
    fs::write(root.join("app.contract"), source).unwrap();
    (dir, root)
}

fn save(root: &Path, source: &str) {
    fs::write(root.join("app.contract"), source).unwrap();
}

fn get(server: &DevServer, path: &str) -> (u16, String) {
    let (status, _, body) = super::super::tests::request(server, "GET", path, "");
    (status, body)
}

/// Wait for the check as the loop of `exact dev` does.
fn ended(server: &DevServer) -> u64 {
    assert!(server.omitted.is_running());
    for _ in 0..3000 {
        if let Some(generation) = server.checked() {
            return generation;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("the check did not end");
}

fn report(server: &mut DevServer, inputs: &mut InputWatch) -> Option<String> {
    let generation = ended(server);
    server.report_checked(generation, inputs)
}

#[test]
fn the_errors_of_what_a_page_leaves_out_follow_the_page_once() {
    let (_dir, root) = app(APP);
    let mut inputs = InputWatch::new(&root);
    let mut server = DevServer::bind(root.clone(), Some(0), false, false).unwrap();
    let first = server.refresh();
    assert!(first.passed && first.checking, "{}", first.summary);
    assert_eq!(get(&server, "/").0, 200);
    let ask = |server: &DevServer, revision: &str, check: u64| {
        let path = format!("/__exact_dev/version?{revision}&check={check}&texts");
        get(server, &path).1
    };
    assert_eq!(ask(&server, &first.revision, 0), first.revision);

    let told = report(&mut server, &mut inputs).expect("the check finds the error");
    assert!(
        told.contains(&first.revision) && told.contains("absent"),
        "{told}"
    );
    assert_eq!(server.checked(), None);
    let page = ask(&server, &first.revision, 0);
    let text = page.strip_prefix(&format!("{}\n1\n", first.revision));
    assert!(text.is_some_and(|text| told.ends_with(text)), "{page}");
    assert_eq!(
        ask(&server, &first.revision, 1),
        first.revision,
        "told twice"
    );
    assert_eq!(get(&server, "/").0, 200, "the page stays");

    // A build of the same site lets go of the errors until its own check has ended.
    fs::write(root.join("notes.txt"), "unused").unwrap();
    assert_eq!(server.refresh().revision, first.revision);
    let gone = format!("{}\n0\n", first.revision);
    assert_eq!(ask(&server, &first.revision, 1), gone);
    let told = report(&mut server, &mut inputs).expect("the error still stands");
    assert!(told.contains("absent"), "{told}");

    save(&root, &APP.replace(" aria-controls=\"absent\"", ""));
    let repaired = server.refresh();
    let gone = format!("{}\n0\n", repaired.revision);
    assert_eq!(ask(&server, &first.revision, 2), gone);
    let told = report(&mut server, &mut inputs).unwrap();
    assert!(told.contains("no errors now"), "{told}");

    // An error of the page itself stops the page, and nothing is checked beside it.
    save(
        &root,
        &APP.replace("\"Ready\"", "\"Ready\" aria-controls=\"gone\""),
    );
    let failed = server.refresh();
    assert!(!failed.passed && !failed.checking && failed.summary.contains("gone"));
    assert!(!server.omitted.is_running());
    assert_eq!(get(&server, "/").0, 500);
}

/// Seed: a check that goes on after an edit and then reports an error of the old sources.
#[test]
fn seeded_an_error_from_before_an_edit_is_refused() {
    let (_dir, root) = app(APP);
    let mut inputs = InputWatch::new(&root);
    let mut server = DevServer::bind(root.clone(), Some(0), false, false).unwrap();
    assert!(server.refresh().passed);
    let old = Diagnostic::new(exact_diag::ids::CHECK_FINDING, "old error");

    // It ends before the edit, and the edit is seen before the error is shown.
    let (generation, errors) = (server.generation, vec![old.clone()]);
    let check = move |_: &mut WholeCache, _: &Arc<AtomicBool>| (errors, Vec::new());
    server
        .omitted
        .start(generation, SystemTime::now(), &[], Some(check));
    let generation = ended(&server);
    save(&root, &APP.replace("Ready", "Second"));
    let mut built = 0;
    inputs.rebuild(false, |inputs| {
        built += 1;
        let _ = server.refresh_inputs(inputs);
    });
    assert_eq!(built, 1);
    assert_eq!(server.report_checked(generation, &mut inputs), None);

    // It still runs at the edit, which stops it. The check of the edit waits for it.
    let (begin, has_begun) = mpsc::channel();
    let (stopped, was_stopped) = mpsc::channel();
    let (end, goes_on) = mpsc::channel::<()>();
    let check = move |_: &mut WholeCache, stop: &Arc<AtomicBool>| {
        begin.send(()).unwrap();
        while !stop.load(Ordering::Relaxed) {
            thread::yield_now();
        }
        stopped.send(()).unwrap();
        goes_on.recv().unwrap();
        (vec![old], Vec::new())
    };
    server
        .omitted
        .start(server.generation, SystemTime::now(), &[], Some(check));
    has_begun.recv_timeout(Duration::from_secs(60)).unwrap();
    save(&root, &APP.replace("Ready", "Third"));
    let third = server.refresh();
    assert!(third.passed && third.checking, "{}", third.summary);
    was_stopped.recv_timeout(Duration::from_secs(60)).unwrap();
    assert_eq!(server.checked(), None, "two checks ran at once");
    end.send(()).unwrap();
    let told = report(&mut server, &mut inputs).unwrap();
    assert!(
        told.contains("absent") && !told.contains("old error"),
        "{told}"
    );
    assert!(told.contains(&third.revision), "{told}");
}

#[test]
fn a_refused_save_takes_the_errors_of_the_page_before_it() {
    let (_dir, root) = app(APP);
    let manifest =
        r#"{"app":{"id":"com.example.omitted","name":"Omitted"},"compiler":{"maxSites":12}}"#;
    fs::write(root.join("app.json"), manifest).unwrap();
    let mut inputs = InputWatch::new(&root);
    let mut server = DevServer::bind(root.clone(), Some(0), false, false).unwrap();
    let first = server.refresh();
    assert!(first.passed, "{}", first.summary);
    assert!(report(&mut server, &mut inputs).is_some());
    let shown = |server: &DevServer| {
        let path = format!("/__exact_dev/version?{}&check=1&texts", first.revision);
        get(server, &path).1
    };
    assert_eq!(shown(&server), first.revision);

    // The save repairs the error and goes over the compiler's budget, which keeps the page.
    let repaired = APP.replace(" aria-controls=\"absent\"", "");
    let large = "        text \"More\"\n".repeat(12);
    save(&root, &format!("{repaired}{large}"));
    let refused = server.refresh();
    assert!(!refused.passed && refused.revision == first.revision);
    assert_eq!(shown(&server), format!("{}\n0\n", first.revision));

    // Undoing both brings the same page and its errors back.
    save(&root, APP);
    assert_eq!(server.refresh().revision, first.revision);
    assert!(report(&mut server, &mut inputs).is_some());
}

#[test]
fn a_page_that_no_longer_leaves_the_error_out_says_that_it_is_gone() {
    let (_dir, root) = app(APP);
    let mut inputs = InputWatch::new(&root);
    let mut server = DevServer::bind(root.clone(), Some(0), false, false).unwrap();
    assert!(server.refresh().passed);
    assert!(report(&mut server, &mut inputs).is_some());
    save(&root, "component App:\n  view:\n    text \"Ready\"\n");
    assert!(server.refresh().passed);
    let told = report(&mut server, &mut inputs).unwrap();
    assert!(told.contains("no errors now"), "{told}");
    assert!(server.refresh().passed && !server.omitted.is_running());
}

/// Run a check that ends only some time after it was stopped, and wait until it has begun.
fn start_slow_to_stop(checker: &mut Checker, done: &Arc<AtomicBool>) {
    let done = Arc::clone(done);
    let (begin, has_begun) = mpsc::channel();
    let check = move |_: &mut WholeCache, stop: &Arc<AtomicBool>| {
        begin.send(()).unwrap();
        while !stop.load(Ordering::Relaxed) {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(200));
        done.store(true, Ordering::Relaxed);
        Found::default()
    };
    checker.start(1, SystemTime::now(), &[], Some(check));
    has_begun.recv_timeout(Duration::from_secs(60)).unwrap();
}

#[test]
fn a_check_that_still_waits_at_the_next_save_is_dropped() {
    let mut checker = Checker::default();
    let first_done = Arc::new(AtomicBool::new(false));
    let start = SystemTime::now();
    start_slow_to_stop(&mut checker, &first_done);
    // The second check waits for the first one when the third build starts.
    let (plan, ran) = (Arc::new(()), Arc::new(AtomicBool::new(false)));
    let (held, told) = (Arc::clone(&plan), Arc::clone(&ran));
    let second = move |_: &mut WholeCache, _: &Arc<AtomicBool>| {
        let _held = held;
        told.store(true, Ordering::Relaxed);
        Found::default()
    };
    checker.start(2, start, &[], Some(second));
    checker.stop();
    assert_eq!(Arc::strong_count(&plan), 1, "its plan stays in memory");
    let third = |_: &mut WholeCache, _: &Arc<AtomicBool>| Found::default();
    checker.start(3, start, &[], Some(third));
    while checker.ended().is_none() {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(checker.take(3).is_some() && first_done.load(Ordering::Relaxed));
    assert!(!ran.load(Ordering::Relaxed), "the dropped check ran");
}

#[test]
fn a_server_that_stops_waits_for_its_check() {
    let (_dir, root) = app(APP);
    let mut server = DevServer::bind(root, Some(0), false, false).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    start_slow_to_stop(&mut server.omitted, &done);
    drop(server);
    assert!(done.load(Ordering::Relaxed));
}

#[test]
fn what_only_the_check_read_is_watched() {
    let (_dir, root) = app("component App:\n  view:\n    text \"Ready\"\n");
    let outside = tempfile::tempdir().unwrap();
    let (import, script) = (outside.path().join("import"), root.join("later.ts"));
    fs::write(&import, "one").unwrap();
    fs::write(&script, "one").unwrap();
    let mut inputs = InputWatch::new(&root);
    let started = SystemTime::now() + Duration::from_secs(5);
    let rebuilt = |inputs: &mut InputWatch| {
        let mut built = false;
        inputs.rebuild(false, |_| built = true);
        built
    };
    // While it runs, a script that the build did not read can be one that the check reads.
    inputs.observe(crate::ops::dev::SourceTarget::Web, Vec::new(), true);
    fs::write(&script, "two").unwrap();
    assert!(!rebuilt(&mut inputs));
    inputs.expect_more_scripts();
    fs::write(&script, "three").unwrap();
    assert!(rebuilt(&mut inputs));

    inputs.observe_checked(vec![import.clone()], started);
    assert!(!rebuilt(&mut inputs));
    fs::write(&import, "three").unwrap();
    assert!(rebuilt(&mut inputs));
    fs::write(&script, "four").unwrap();
    assert!(!rebuilt(&mut inputs));
}
