use super::*;

#[test]
fn seeded_wall_time_tracks_clock_corrections_and_zone_changes() {
    let time = WallTime {
        epoch_at_zero: 1_700_000_000_000.,
        utc_offset: -480.,
    };
    let mut sample = WallSample {
        time,
        zone: "America/Los_Angeles".into(),
    };
    let mut next = sample.clone();
    next.time.epoch_at_zero += 0.5;
    assert!(!sample.update(next.clone()));
    assert_eq!(sample.time, time);
    next.time.epoch_at_zero += 3_600_000.;
    assert!(sample.update(next.clone()));
    assert_eq!(sample.time, next.time);
    next.time.epoch_at_zero -= 30_000.;
    assert!(sample.update(next.clone()));
    next.zone = "America/Vancouver".into();
    assert!(sample.update(next.clone()));
    next.time.utc_offset = -420.;
    assert!(sample.update(next.clone()));
    assert_eq!(sample.time.utc_offset, -420.);
    assert!(!sample.update(next));
}

#[test]
fn seeded_elapsed_time_uses_the_same_origin_as_the_wall_sample() {
    let now = gtk4::glib::DateTime::from_unix_utc(1_700_000_000).unwrap();
    let time = wall_at(&now, 3250., 3252.).unwrap();
    assert_eq!(time.epoch_at_zero, 1_699_999_996_749.);
    assert_eq!(time.utc_offset, 0.);
    let plan = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
    assert!(Clock::new(&plan).unwrap().is_none());
}

#[test]
fn seeded_late_wake_updates_the_departure_once() {
    use super::super::backend::Backend;
    let plan = contract::compile(
        r#"type Clock = { epochAtZero: number }
component App:
  resource clock = exactTime() as shape Clock
  state seededEpoch = 1787915400000
  derive realOffset = clock.epochAtZero - seededEpoch
  derive departure = seededEpoch + 600000 + realOffset
  view:
    text departure.toString() testId="departure"
"#,
    )
    .unwrap();
    let mut host = seeded_clock_host(plan);
    assert_eq!(host.text("departure").as_deref(), Some("1700000600000"));
    assert_eq!(Backend::deadline(&mut host), Some(1000.));
    Backend::wake(&mut host, 12_500.).unwrap();
    assert_eq!(Backend::deadline(&mut host), Some(13_500.));
    host.frame().unwrap();
    let epoch = host.wall.as_ref().unwrap().poll.sample.time.epoch_at_zero;
    assert_ne!(epoch, 1_700_000_000_000.);
    let departure = host.text("departure").unwrap().parse::<f64>().unwrap();
    assert!((departure - epoch - 600_000.).abs() < 0.01);
}

#[test]
fn seeded_countdown_starts_at_wall_time_without_a_clock_resource() {
    let plan = contract::compile(
        r#"component App:
  view:
    time datetime=1700000300000 format="countdown" testId="remaining"
"#,
    )
    .unwrap();
    assert!(plan.resources.is_empty());
    let mut host = seeded_clock_host(plan);
    assert_eq!(host.text("remaining").as_deref(), Some("05:00"));
    host.lend_clock(Box::new(|| 1_000.)).unwrap();
    host.wake(1_000.).unwrap();
    host.frame().unwrap();
    assert_eq!(host.text("remaining").as_deref(), Some("04:59"));
}

struct Trips(Vec<(String, String)>, String);

impl crate::Http for Trips {
    fn fetch(&mut self, method: &str, url: &str, body: &[u8]) -> exact_engine_api::Reply {
        self.0.push((method.into(), url.into()));
        if method == "PATCH" {
            let edit: serde_json::Value = serde_json::from_slice(body).unwrap();
            self.1 = edit["title"].as_str().unwrap().into();
        }
        let row = serde_json::json!({"id": 7, "title": self.1});
        let list = url.ends_with("/trips");
        let body = if list { serde_json::json!([row]) } else { row };
        exact_engine_api::Reply::Response {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        }
    }
}

#[test]
fn a_saved_edit_and_the_countdown_share_a_translated_window() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("strings")).unwrap();
    for (name, text) in [
        ("strings/en.json", r#"{"trips":"Trips"}"#),
        ("strings/de.json", r#"{"trips":"Reisen"}"#),
        (
            "app.json",
            r#"{"app":{"id":"org.example.trips","name":"Trips"}}"#,
        ),
        ("app.contract", include_str!("trips.contract")),
    ] {
        std::fs::write(root.path().join(name), text).unwrap();
    }
    let plan = contract::compile_path(&root.path().join("app.contract")).unwrap();
    let mut host = clock_host(plan, Trips(Vec::new(), "Coast".into()));
    assert_eq!(host.text("heading").as_deref(), Some("Trips"));
    assert_eq!(host.text("trip-7").as_deref(), Some("Coast"));
    assert_eq!(host.text("remaining").as_deref(), Some("05:00"));
    host.press(host.find("rename").unwrap()).unwrap();
    host.lend_clock(Box::new(|| 1_000.)).unwrap();
    host.wake(1_000.).unwrap();
    host.settle().unwrap();
    host.frame().unwrap();
    assert_eq!(host.text("remaining").as_deref(), Some("04:59"));
    assert_eq!(host.text("trip-7").as_deref(), Some("Harbor"));
    assert_eq!(host.text("first").as_deref(), Some("Harbor"));
}

fn seeded_clock_host(plan: exact_plan::Plan) -> crate::Host {
    clock_host(plan, ())
}

fn clock_host<H: crate::Http>(plan: exact_plan::Plan, http: H) -> crate::Host<(), H> {
    let mut clock = Clock::new(&plan).unwrap().unwrap();
    clock.poll.sample.time.epoch_at_zero = 1_700_000_000_000.;
    let mut host = crate::Host::start_measured(
        plan,
        (1, "/", |engine| clock.boot(engine)),
        (),
        http,
        (400, 300),
        exact_linux_api::desktop_links(),
        Box::new(crate::font::Measurer),
    )
    .unwrap();
    host.wall = Some(clock);
    host.settle().unwrap();
    host.frame().unwrap();
    host
}

#[cfg(feature = "origin")]
#[test]
fn seeded_a_late_wake_corrects_the_date_before_a_timer_reads_it() {
    use exact_engine_api::{Answered, Engine, Question, DEFAULT_VIEWPORT};
    use exact_engine_origin::{Collecting, CollectionLinks, Origin};
    use exact_origin_state::{time::launching_with, Draws};

    let source = include_str!("../../../../apps/notes/fixtures/local/app.contract")
        .replacen(
            "  action typeDraft",
            "  state read = 0
  task look mount:
    after(20, looked)
  action looked:
    read = wall.epochAtZero
  action typeDraft",
            1,
        )
        .replacen(
            "    column gap=8:\n",
            "    column gap=8:\n      text read.toString() testId=\"read\"\n",
            1,
        );
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app.contract");
    std::fs::write(&path, source).unwrap();
    let app = contract::compile_path_collection_mapped(&path).unwrap();
    let mut engine = Collecting::from_styled_selected(
        &app.envelope,
        1,
        Box::new(crate::font::Measurer),
        DEFAULT_VIEWPORT,
        exact_linux_api::desktop_links(),
        CollectionLinks::for_admitted_plan(&app.plan),
        Origin {
            app_id: app.plan.plan().app_id.clone(),
            epoch: 1,
            draws: Draws::Live(Box::new(|| [0; 16])),
        },
    )
    .unwrap();
    let mut poll = WallPoll::start(|_| {
        Ok(WallSample {
            time: WallTime {
                epoch_at_zero: 10_000.,
                utc_offset: 0.,
            },
            zone: "UTC".into(),
        })
    })
    .unwrap();
    launching_with(poll.launch(), || engine.open("/")).unwrap();
    assert!(super::super::origin::clock(&mut engine, poll.origin).unwrap());
    assert_eq!(engine.wall_time().epoch_at_zero, 10_000.);
    assert_eq!(engine.timer_deadline().unwrap().0, 20.);
    run_timers(Some(&mut poll), 12_500., &mut engine).unwrap();
    let corrected = poll.sample.time;
    assert_ne!(corrected.epoch_at_zero, 10_000.);
    assert_eq!(engine.wall_time(), corrected);
    assert_eq!(engine.timer_deadline(), None);
    assert_eq!(poll.deadline(None), Some(13_500.));
    let test_id = "read".into();
    let Ok(Answered::Node(Some(node))) = engine.sync(Question::Find { test_id }) else {
        panic!("no text")
    };
    let read = engine.sync(Question::Text { node });
    let epoch = corrected.epoch_at_zero.to_string();
    assert_eq!(read, Ok(Answered::Texts(vec![epoch])));
}
