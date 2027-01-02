use super::*;

#[test]
fn live_watch_pulse() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let manifest = app.join("app.json");
    fs::write(&manifest, r#"{
      "app":{"id":"org.example.workout","name":"Workout"},
      "grants":["device.health-read","device.workout-processing"],
      "apple":{"permissions":{"NSHealthShareUsageDescription":"Show heart rate during your workout."}},
      "watch":{"source":"watch.contract","component":"Workout"}
    }"#).unwrap();
    let run = |args: &str| {
        exact_cli::run(
            &args
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
            app,
        )
    };
    for module in ["watch-pulse", "watch-workout"] {
        let result = run(&format!("module install {module}"));
        assert_eq!(result.verdict, Verdict::Pass, "{result:?}");
    }
    let guide = include_str!("../../../modules/AUTHORING.md");
    for (file, source) in [
        (
            "watch.contract",
            include_str!("../../../modules/schema/src/local/install/watch-workout/watch.contract"),
        ),
        (
            "app.contract",
            include_str!("../../../modules/schema/src/local/install/watch-pulse/app.contract"),
        ),
    ] {
        assert!(guide.contains(source), "{file}");
        fs::write(app.join(file), source).unwrap();
    }
    let check = || run("check ios --strict");
    let result = check();
    assert_eq!(result.verdict, Verdict::Pass, "{result:?}");
    let wrong_host = run("check android --strict");
    assert!(
        wrong_host
            .findings
            .iter()
            .any(|f| f.message.contains("watch-pulse")),
        "{wrong_host:?}"
    );
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    doc["watch"]["sync"] = serde_json::json!({"state":["saved"]});
    fs::write(manifest, doc.to_string()).unwrap();
    let conflict = check();
    assert!(
        conflict
            .findings
            .iter()
            .any(|f| f.message.contains("watch.sync") && f.message.contains("WatchConnectivity")),
        "{conflict:?}"
    );
}

/// One page passes `audioSession` and reads the audio status on every host with a provider.
/// An earlier copy of the module keeps the refusals that match its own providers.
#[test]
fn a_shared_page_sets_the_speech_audio_session_and_reads_the_audio_status() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"example.cards","name":"Cards"}}"#,
    )
    .unwrap();
    let install = ["module", "install", "speech-synthesis"].map(String::from);
    let out = exact_cli::run(&install, app);
    assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
    let check = |host: &str, refusal: Option<&str>| {
        let out = exact_cli::run(&["check".into(), host.into()], app);
        let said = format!("{:?}", out.findings);
        match refusal {
            None => assert_eq!(out.verdict, Verdict::Pass, "{host}: {said}"),
            Some(why) => assert!(
                out.verdict != Verdict::Pass && said.contains(why),
                "{host}: {said}"
            ),
        }
    };
    let guide = include_str!("../../../modules/AUTHORING.md");
    let (_, section) = guide
        .split_once(r#"Pass `audioSession="ambient"`"#)
        .unwrap();
    let mut examples = section.split("```contract\n").skip(1);
    let mut example = || examples.next().unwrap().split_once("```").unwrap().0;
    let (page, card) = (example(), example());
    assert!(
        page.contains(r#"audioSession="ambient""#) && card.contains("speechSynthesisAudioStatus()")
    );
    let script = r#"import { speak as say } from "local/speech-synthesis"
async function listen() {
  return say({ text: "tea", lang: "en-US", rate: null, queue: null, voice: null, audioSession: "voicePrompt" })
}"#;
    let entry = app.join("app.contract");
    let blank = "component Cards:\n  view:\n    text \"Tea\"\n";
    let ts = app.join("app.ts");
    for source in [page, card] {
        fs::write(&entry, source).unwrap();
        for host in ["ios", "macos", "android", "web"] {
            check(host, None);
        }
        for host in ["linux", "windows"] {
            check(host, Some(&format!("needs a {host} implementation")));
        }
    }
    fs::write(&entry, page.replace("ambient", "recording")).unwrap();
    for host in ["ios", "macos", "android", "web"] {
        check(host, Some("recording"));
    }
    fs::write(&entry, blank).unwrap();
    fs::write(&ts, script).unwrap();
    check("web", None);

    let provider = app.join("modules/speech-synthesis/web/index.mjs");
    let source = fs::read_to_string(&provider).unwrap();
    let earlier = source.replace(
        "Choose ambient or voicePrompt for audioSession",
        "Omit audioSession outside iOS.",
    );
    assert_ne!(source, earlier);
    fs::write(&provider, earlier).unwrap();
    check("ios", None);
    check("web", Some("refuses `audioSession` on `web`"));
    fs::write(&ts, script.replace(r#""voicePrompt""#, "null")).unwrap();
    check("web", None);
    fs::remove_file(&ts).unwrap();
    for (source, refusal) in [
        (page, "install it again, or omit `audioSession`"),
        (
            card,
            "Remove `speechSynthesisAudioStatus` from `local/speech-synthesis`",
        ),
    ] {
        fs::write(&entry, source).unwrap();
        check("ios", None);
        for host in ["macos", "android", "web"] {
            check(host, Some(refusal));
        }
    }
}
