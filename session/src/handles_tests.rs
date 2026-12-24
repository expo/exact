use super::*;

#[test]
fn a_newer_walk_stops_the_older_one_and_every_walk_answers() {
    const BOUND: Duration = Duration::from_secs(20);
    let session = tempfile::tempdir().unwrap();
    let walks: Verifier = Arc::new(|_, request, cancelled| {
        assert_ne!(request.states, Some(1), "a walk that panics");
        let began = Instant::now();
        while !cancelled.load(Ordering::Relaxed) {
            assert!(began.elapsed() < BOUND / 2, "nothing stopped the walk");
            std::thread::sleep(Duration::from_millis(1));
        }
        OpenVerdict {
            result: serde_json::json!({"receipt": "late"}),
            text: String::new(),
            findings: vec![],
        }
    });
    let mut handles = Handles::default();
    let (calls, ended) = std::sync::mpsc::channel();
    let start = |handles: &mut Handles, states| {
        let request = VerifyRequest {
            states,
            ..Default::default()
        };
        let dir = session.path();
        let made = handles.verify(Some(&walks), Some(dir), dir, request, calls.clone());
        made.unwrap().handle
    };
    let older = start(&mut handles, None);
    let newer = start(&mut handles, None);

    let Msg::Verified(handle, late, at) = ended.recv_timeout(BOUND).unwrap() else {
        panic!("a walk ends as Verified");
    };
    assert_eq!(handle, older, "only the older walk ended");
    handles.finish(&handle, late, at);
    let kept = &handles.work[&older].info;
    assert_eq!(kept.state, "refused");
    let findings = &kept.verdict.as_ref().unwrap().findings;
    assert!(findings[0].message.contains(&newer), "{findings:?}");
    assert_eq!(handles.work[&newer].info.state, "running");

    handles.join();
    let Ok(Msg::Verified(handle, stopped, _)) = ended.try_recv() else {
        panic!("the end waits for the newer walk");
    };
    assert_eq!((handle, stopped.findings.len()), (newer, 0));
    start(&mut handles, Some(1));
    let Msg::Verified(_, panicked, _) = ended.recv_timeout(BOUND).unwrap() else {
        panic!("a panic ends as Verified");
    };
    assert_eq!(panicked.findings[0].id, "session.refused");
}
