//! `exact clock web` moves the clock of an open page (LLP 1172.025 A2a).
use super::*;
use std::time::{Duration, Instant, SystemTime};

const HOUR: f64 = 3_600_000.;

/// `NOW` is the time of the launch. The long timers leave a slow machine an hour to reach the step.
const APP: &str = r#"routes nav:
  home "/"
  other "/other"

type Clock = { epochAtZero: number }

component App:
  resource wall = exactTime() as shape Clock
  state log = ""
  state read = -1
  mutation answered as shape number then landed
  task soon mount:
    after(20, quick)
  task second mount:
    after(3600010, late)
  task first mount:
    after(3600000, ask)
  task last mount:
    after(9000000, end)
  action quick:
    log = log + "q"
  action ask:
    log = log + "a"
    send answered = echo(7)
  action landed:
    log = log + `${answered ?? 0}`
  action late:
    log = log + "l"
  action end:
    log = log + "e"
  action stamp:
    read = wall.epochAtZero + performanceNow()
  view:
    column:
      text log testId="log"
      text `${read}` testId="read"
      button "Stamp" press=stamp testId="stamp"
      time datetime=NOW format="relative"
"#;

fn launch(seed: &str, source: &str) -> Running {
    let app = tempfile::tempdir().unwrap();
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis();
    let source = source.replace("NOW", &now.to_string());
    let manifest = r#"{"name":"Clock","app":{"id":"org.example.clock","name":"Clock"}}"#;
    let module = "export async function echo(n: number) { return n; }\n";
    for (name, text) in [
        ("app.contract", source.as_str()),
        ("app.json", manifest),
        ("app.ts", module),
    ] {
        std::fs::write(app.path().join(name), text).unwrap();
    }
    let mut run = Running::app(seed, app.path());
    run.host.send(Record::Open("/".into())).result.unwrap();
    run
}

impl Running {
    fn clock(&mut self, by_ms: Option<f64>) -> f64 {
        let answer = self.host.send(Record::Clock { by_ms }).result.unwrap();
        let Answered::Clocked { now_ms } = answer else {
            panic!("{answer:?}");
        };
        now_ms
    }
    fn shown(&mut self, id: &str) -> String {
        let answer = self.host.send(Record::Texts(id.into())).result.unwrap();
        let Answered::Texts(texts) = answer else {
            panic!("{answer:?}");
        };
        texts.concat()
    }
    fn label(&mut self) -> Value {
        self.probe("document.querySelector('time')?.textContent??null")
    }
    /// The label counts minutes on a slow machine.
    fn recent(&mut self) -> bool {
        let label = self.label();
        label == "now" || label.as_str().is_some_and(|text| text.contains("min"))
    }
    /// Leave the document, and wait for the label that the next one shows.
    fn arrive(&mut self, leave: &str) -> Value {
        let before = self.probe("self.exactSessionDocument");
        self.probe(&format!("(setTimeout(()=>{{{leave}}}),true)"));
        let limit = Instant::now() + Duration::from_secs(30);
        loop {
            std::thread::sleep(Duration::from_millis(50));
            // The browser refuses a read while it changes documents.
            let read = json!({"probe":"[self.exactSessionDocument,document.querySelector('time')?.textContent]"});
            exact_session::api::send(&mut self.host.input, &read).unwrap();
            let answer = self.host.read().unwrap();
            let [document, label] = [0, 1].map(|i| answer["result"]["Ok"][i].clone());
            if label.is_string() && document != before {
                return label;
            }
            assert!(Instant::now() < limit, "no document arrived: {answer}");
        }
    }
}

/// What the page got wrong on the way.
fn journey(seed: &str) -> Vec<&'static str> {
    let mut wrong = vec![];
    let mut run = launch(seed, APP);
    let mut check = |fine: bool, what| {
        if !fine {
            wrong.push(what);
        }
    };
    let bound = if seed == "clock-held" { 1 } else { 30 };
    let limit = Instant::now() + Duration::from_secs(bound);
    while run.shown("log") != "q" && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
    check(run.shown("log") == "q", "a timer runs in real time");
    check(run.recent(), "the page starts at the real time");

    check(run.clock(Some(HOUR / 2.)) == HOUR / 2., "the reading");
    check(run.shown("log") == "q", "no timer is early");
    run.host.send(Record::Press("stamp".into())).result.unwrap();
    check(run.shown("read") == "1800000", "the time in the app");
    check(run.clock(Some(HOUR / 2. + 10.)) == HOUR + 10., "the sum");
    check(run.shown("log") == "qa7l", "a reply lands between timers");
    check(run.label() == "1 hr. ago", "a relative time moves");

    let settled = run.clock(None);
    check(
        run.shown("log") == "qa7le",
        "settle reaches the next deadline",
    );
    check(
        (2. * HOUR..=2.5 * HOUR).contains(&settled),
        "settle stops at the deadline",
    );
    check(run.clock(None) == settled, "settle without a deadline");

    let label = json!("3 hr. ago");
    check(run.clock(Some(HOUR / 2.)) == settled + HOUR / 2., "later");
    check(run.arrive("location.reload()") == label, "a reload");
    check(run.arrive("location.href='/other'") == label, "a document");
    run.host.send(Record::Relaunch).result.unwrap();
    run.host.send(Record::Open("/".into())).result.unwrap();
    check(run.recent(), "a relaunch starts over");
    run.host.send(Record::Close).result.unwrap();
    wrong
}

#[test]
fn the_clock_moves_an_open_page() {
    assert_eq!(journey(""), Vec::<&str>::new());
}

#[test]
fn seeded_clock_faults_are_found() {
    std::thread::scope(|scope| {
        for (seed, found) in [
            ("clock-order", "a reply lands between timers"),
            ("clock-date", "a relative time moves"),
            ("clock-reload", "a reload"),
            ("clock-held", "a timer runs in real time"),
            ("clock-any-timer", "settle without a deadline"),
        ] {
            scope.spawn(move || {
                let wrong = journey(seed);
                assert!(wrong.contains(&found), "{seed}: {wrong:?}");
            });
        }
    });
}

#[test]
fn a_document_that_the_browser_puts_back_follows_the_clock() {
    for (seed, label) in [("clock-back", "2 hr. ago"), ("clock-return", "1 hr. ago")] {
        let mut run = launch(seed, APP);
        run.clock(Some(HOUR));
        run.arrive("location.href='/other'");
        run.clock(Some(HOUR));
        assert_eq!(run.arrive("history.back()"), label, "{seed}");
        run.host.send(Record::Close).result.unwrap();
    }
}

#[test]
fn a_refused_timer_stops_the_clock() {
    let source = r#"component App:
  state broken = false
  state ticks = 0
  derive score = broken ? 1e308 + 1e308 : 1
  task fault mount:
    after(3600000, damage)
  task beat mount:
    every(2000000, tick)
  action damage:
    broken = true
  action tick:
    ticks = ticks + 1
  view:
    text `${score} ${ticks}` testId="score"
"#;
    let mut run = launch("", source);
    let step = Record::Clock {
        by_ms: Some(3. * HOUR),
    };
    let refusal = run.host.send(step).result.unwrap_err();
    assert_eq!(refusal.id, "session.refused");
    assert!(
        refusal.message.starts_with("clock `+10800000`: "),
        "{refusal:?}"
    );
    assert_eq!(run.shown("score"), "1 1");
    let now = run.clock(Some(0.));
    assert!((HOUR / 2. ..=HOUR).contains(&now), "{now}");
    // One step runs each turn of an interval.
    run.clock(Some(HOUR));
    assert_eq!(run.shown("score"), "1 3");
    run.host.send(Record::Close).result.unwrap();
}

#[test]
fn settle_reaches_the_limit_of_a_request_and_the_next_ask_of_a_live_read() {
    let source = r#"source slow() -> number:
  url "https://api.example.com/slow"
  timeout 20000
source fresh() -> number:
  url "https://api.example.com/fresh"
  live
component App:
  resource late = slow() as shape number
  resource count = fresh() as shape number
  view:
    text `${failed(late)} ${count}` testId="state"
"#;
    let mut run = launch("", source);
    let requests = |run: &mut Running| {
        let Ok(Answered::Requests(work)) = run.host.send(Record::Requests).result else {
            panic!("expected requests");
        };
        work
    };
    let targets = |run: &mut Running| {
        let work = requests(run).into_iter();
        work.map(|w| w.target).collect::<Vec<_>>()
    };
    assert_eq!(targets(&mut run), ["late", "count"]);
    let ask = requests(&mut run).pop().unwrap();
    let reply = Completion::Response {
        status: 200,
        headers: vec![],
        body: b"3".to_vec(),
    };
    let answer = run.host.send(Record::Reply {
        capability: ask.capability,
        reply,
    });
    assert!(answer.result.is_ok(), "{answer:?}");
    assert_eq!(run.shown("state"), "false 3");
    assert!(run.clock(None) <= 1000.);
    assert_eq!(targets(&mut run), ["late", "count"]);
    assert!(run.clock(None) <= 20_000.);
    assert_eq!(run.shown("state"), "true 3");
    assert_eq!(targets(&mut run), ["count"]);
    run.host.send(Record::Close).result.unwrap();
}
