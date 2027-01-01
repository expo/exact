//! The session reads the app that `exact dev ios` opened, here a listener that answers as the
//! app's does, and starts no app of its own.
use super::*;
use exact_op::Outcome;
use exact_session::Hosts;
use exact_session_host::{About, Answer, Answered, Host, Record, Revisions, Through, Verdict};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const APP: &str = "component App:
  state count = 0
  state name = \"\"
  action more:
    count = count + 1
  view:
    column:
      text(`${count}`, color=\"#123456\", testId=\"count\")
      input(bind=name, testId=\"pin\", aria-label=\"PIN\")
      button(\"More\", press=more, testId=\"more\")
";

/// An app that shows a count and logs what it is asked.
#[derive(Default)]
struct Shown {
    count: usize,
    pending: bool,
    asked: Vec<String>,
}

impl Shown {
    fn answer(&mut self, record: &Record) -> Answered {
        let wire = serde_json::to_value(record).unwrap();
        let name = wire
            .as_str()
            .or_else(|| wire.as_object()?.keys().next().map(String::as_str));
        self.asked.push(name.unwrap().into());
        match record {
            Record::Texts(_) => Answered::Texts(vec![self.count.to_string()]),
            Record::Url => Answered::Url("/".into()),
            Record::Requests if self.pending => Answered::Requests(vec![
                serde_json::from_value(json!({
                    "capability": {"ticket": 7, "session": 1, "owner": 1, "generation": 1, "kind": "OneShot"},
                    "method": "GET", "url": "/items", "target": "items",
                    "headers": [], "body": [], "forced": false
                })).unwrap()
            ]),
            Record::Requests => Answered::Requests(vec![]),
            Record::Inspect(id) if id == "count" => {
                let start = APP.find("text(").unwrap();
                let end = start + APP[start..].find('\n').unwrap();
                Answered::Inspected {
                    file: "app.contract".into(),
                    site: serde_json::from_value(json!({
                        "source": {"file": 0, "start": start, "end": end},
                        "tokens": []
                    })).unwrap(),
                }
            }
            Record::Style { property, .. } if property == "text_color" => {
                Answered::Style(Some("#123456ff".into()))
            }
            Record::Cancelled => Answered::Cancelled(vec![]),
            Record::Revisions => Answered::Revisions,
            Record::State(_) => Answered::State(Ok(vec![self.count.to_string()])),
            Record::Type { text, .. } => {
                assert_eq!(text, "sample secret");
                Answered::Input { verdict: Verdict::Accepted, through: Through::Platform }
            }
            Record::Press(_) => {
                self.count += 1;
                Answered::Input {
                    verdict: Verdict::Accepted,
                    through: Through::Platform,
                }
            }
            Record::Close => Answered::Closed,
            other => panic!("the app was asked {other:?}"),
        }
    }
}

type App = Arc<Mutex<Shown>>;

fn app(count: usize) -> App {
    Arc::new(Mutex::new(Shown {
        count,
        ..Shown::default()
    }))
}

/// Answer at `socket` as the development listener does.
fn listen(socket: &Path, app: &App) {
    let (listener, app) = (UnixListener::bind(socket).unwrap(), app.clone());
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = BufReader::new(client.unwrap());
            let mut line = String::new();
            client.read_line(&mut line).unwrap();
            let answer = app
                .lock()
                .unwrap()
                .answer(&serde_json::from_str(&line).unwrap());
            let result = json!({ "Ok": answer });
            let texts = result["Ok"]["texts"].clone();
            let at = json!({ "applied": 1, "presented": 1 });
            let style = &result["Ok"]["style"];
            let reply = json!({ "at": at, "result": result, "platformTexts": texts, "platformStyle": style });
            writeln!(client.get_mut(), "{reply}").unwrap();
        }
    });
}

/// The copy that `exact open ios` starts.
struct Copy(About, App);

impl Host for Copy {
    fn about(&self) -> &About {
        &self.0
    }
    fn send(&mut self, record: Record) -> Answer {
        let answered = self.1.lock().unwrap().answer(&record);
        Answer {
            at: Revisions::default(),
            result: Ok(answered),
        }
    }
}

struct Folder {
    dir: tempfile::TempDir,
    copies: Arc<AtomicUsize>,
    _session: exact_session::Handle,
}

impl Folder {
    fn new() -> Self {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        std::fs::write(dir.path().join("app.contract"), APP).unwrap();
        let copies = Arc::new(AtomicUsize::new(0));
        let started = copies.clone();
        let hosts = Hosts::default()
            .carrier(
                "ios",
                Arc::new(move |_, _| {
                    started.fetch_add(1, Ordering::SeqCst);
                    let about = About {
                        host: "ios".into(),
                        design: String::new(),
                        platform: None,
                        refuses: vec![],
                    };
                    Ok(Box::new(Copy(about, app(70))))
                }),
            )
            .carrier(
                "macos",
                Arc::new(|_, _| Err("launched a Studio copy".into())),
            )
            .attaching(
                "macos",
                Arc::new(|socket| Box::new(exact_session_ios::Attached::macos(socket))),
            )
            .attaching(
                "ios",
                Arc::new(|socket| Box::new(exact_session_ios::Attached::new(socket))),
            );
        let builder = crate::APP_BUILDER;
        let verifier = exact_session_verify::with_builder(builder);
        let at = exact_session::default_dir(dir.path()).unwrap();
        let started =
            exact_session::start_deferred(&at, dir.path(), hosts, builder, verifier).unwrap();
        let exact_session::Started::New(session) = started else {
            panic!("the folder is new");
        };
        Self {
            dir,
            copies,
            _session: session,
        }
    }

    fn parse(&self, line: &str) -> (&'static crate::spec::OpSpec, exact_op::Request) {
        let argv: Vec<_> = line.split(' ').map(String::from).collect();
        let parsed = crate::parse::parse(&crate::grammar(), &argv, self.dir.path());
        parsed.unwrap_or_else(|why| panic!("exact {line}: {why:?}"))
    }

    fn exact(&self, line: &str) -> Outcome {
        let (op, request) = self.parse(line);
        (op.handler)(&request)
    }

    fn passes(&self, line: &str) -> Value {
        let done = self.exact(line);
        assert!(
            done.findings.is_empty(),
            "exact {line}: {:?}",
            done.findings
        );
        done.result
    }

    fn refuses(&self, line: &str, because: &str) {
        let done = self.exact(line);
        let [refusal] = &done.findings[..] else {
            panic!("exact {line} was not refused");
        };
        let verb = line.split(' ').next().unwrap();
        for part in [verb, because] {
            assert!(refusal.message.contains(part), "exact {line}: {refusal:?}");
        }
    }

    fn shows(&self, count: usize) {
        let shown = self.passes("show ios count");
        assert_eq!(shown["texts"], json!([count.to_string()]));
    }

    fn sharing(&self) -> Sharing {
        Sharing::pair(&self.parse("dev ios").1).unwrap().0
    }

    fn open(&self, sharing: &mut Sharing, name: &str, app: &App) {
        let socket = self.dir.path().join(name);
        listen(&socket, app);
        sharing.opened(Some(socket));
    }
}

#[test]
fn commands_read_the_open_app_and_a_reload_keeps_it() {
    let (folder, first, second) = (Folder::new(), app(3), app(5));
    let mut sharing = folder.sharing();
    folder.open(&mut sharing, "first", &first);
    folder.shows(3);
    // The person presses the button.
    first.lock().unwrap().count = 4;
    folder.shows(4);
    folder.passes("requests ios");
    folder.passes("wait ios --state count==4 --within 0");
    first.lock().unwrap().asked.clear();
    for line in [
        "answer ios 99 --failed x",
        "clock ios +5",
        "reopen ios 0.0000000000000000",
        "set-style ios count --property opacity --value 0",
        "set-token ios ink --value #000000",
        "open ios /",
        "open ios / --live",
        "scroll ios count --by 5 --drag-ms 50",
        "record ios pager --frames start",
    ] {
        folder.refuses(line, "a person owns the app");
    }
    folder.refuses("clock ios +5", "then `exact open ios /`.");
    let frames = "record ios pager --frames start";
    folder.refuses(frames, "then `exact open ios / --live`.");
    folder.open(&mut sharing, "second", &second);
    folder.shows(5);
    assert_eq!(first.lock().unwrap().asked, Vec::<String>::new());
    assert_eq!(folder.copies.load(Ordering::SeqCst), 0);
}

#[test]
fn inspect_reads_the_colour_of_the_mounted_label() {
    let folder = Folder::new();
    let mut sharing = folder.sharing();
    folder.open(&mut sharing, "app", &app(3));
    let inspected = folder.passes("inspect ios count");
    assert_eq!(inspected["styles"][0]["value"], "#123456ff", "{inspected}");
}

#[test]
fn the_same_listener_keeps_its_tickets() {
    let (folder, open) = (Folder::new(), app(3));
    let mut sharing = folder.sharing();
    folder.open(&mut sharing, "app", &open);
    open.lock().unwrap().pending = true;
    assert_eq!(folder.passes("requests ios")["outstanding"][0]["ticket"], 7);
    sharing.toggle_input().unwrap();
    sharing.opened(Some(folder.dir.path().join("app")));
    open.lock().unwrap().pending = false;
    let wait = "wait ios --settled 7 --within 0";
    assert_eq!(folder.passes(wait)["held"], "request 7 settled");
    folder.open(&mut sharing, "new", &app(0));
    let missed = folder.exact(wait);
    assert!(missed.findings[0]
        .message
        .contains("no request 7 was released"));
}

#[test]
fn agent_input_needs_a_running_apple_app() {
    let folder = Folder::new();
    for host in ["ios --once", "web", "macos --once", "linux", "windows"] {
        folder.refuses(
            &format!("dev {host} --agent-input --pick --no-interactive"),
            "--agent-input",
        );
    }
    let (_, request) = folder.parse("dev ios --agent-input --no-interactive");
    let mut sharing = Sharing::pair(&request).unwrap().0;
    folder.open(&mut sharing, "app", &app(0));
    assert_eq!(folder.passes("press ios more")["through"], "platform");
    folder.shows(1);
}

#[test]
fn a_person_allows_input_and_takes_it_back() {
    let (folder, open) = (Folder::new(), app(3));
    let mut sharing = folder.sharing();
    assert!(sharing.toggle_input().is_err(), "no app is open");
    folder.open(&mut sharing, "app", &open);
    for line in [
        "press ios more",
        "type ios more --text hi",
        "scroll ios more --by 5",
        "back ios",
    ] {
        folder.refuses(line, "needs permission");
    }
    assert!(open.lock().unwrap().asked.is_empty());
    folder.shows(3);
    sharing.toggle_input().unwrap();
    assert_eq!(folder.passes("press ios more")["through"], "platform");
    folder.shows(4);
    folder.refuses("clock ios settle", "a person owns the app");
    sharing.toggle_input().unwrap();
    folder.refuses("press ios more", "needs permission");
    folder.shows(4);
}

#[test]
fn closing_the_host_or_ending_dev_leaves_the_app_open() {
    let (folder, open) = (Folder::new(), app(3));
    let mut sharing = folder.sharing();
    folder.open(&mut sharing, "app", &open);
    assert_eq!(folder.passes("close ios")["closed"], json!(["ios"]));
    assert_eq!(open.lock().unwrap().asked, Vec::<String>::new());
    folder.shows(70);
    folder.passes("close ios");
    folder.open(&mut sharing, "again", &open);
    folder.shows(3);

    // With an engine of its own, the session stays after `exact dev` ends.
    folder.passes("open /");
    drop(sharing);
    let until = Instant::now() + Duration::from_secs(10);
    while folder.passes("show ios count")["texts"] != json!(["70"]) {
        assert!(Instant::now() < until, "the app stayed attached");
    }
}

#[test]
fn a_session_with_only_the_open_app_ends_with_dev() {
    let (folder, open) = (Folder::new(), app(3));
    let mut sharing = folder.sharing();
    folder.open(&mut sharing, "app", &open);
    drop(sharing);
    let at = exact_session::default_dir(folder.dir.path()).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while Client::connect(&at).is_ok() {
        assert!(Instant::now() < until, "the session outlived `exact dev`");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_first_app_keeps_the_name() {
    let (folder, open) = (Folder::new(), app(3));
    folder.shows(70);
    let mut sharing = folder.sharing();
    folder.open(&mut sharing, "app", &open);
    folder.shows(70);
    assert!(sharing
        .toggle_input()
        .unwrap_err()
        .contains("exact close ios"));
    folder.passes("close ios");
    sharing.toggle_input().unwrap();
    folder.shows(3);
}

#[test]
fn a_display_listener_cannot_take_session_commands() {
    use super::super::{make_listener, IosRunner};

    let folder = Folder::new();
    let mut runner = IosRunner::new(folder.dir.path().to_owned());
    runner.sharing = Some(folder.sharing());
    runner.listener = make_listener(true).unwrap();
    runner.share_current();
    folder.refuses("show ios", NO_LISTENER);
    assert_eq!(
        runner.sharing.as_mut().unwrap().toggle_input().unwrap_err(),
        NO_LISTENER
    );
}

#[test]
fn an_app_that_no_command_can_read_is_refused_by_the_reason() {
    let folder = Folder::new();
    let mut sharing = folder.sharing();
    sharing.opened(None);
    let quit = |folder: &Folder, why: &str| {
        let done = folder.exact("show ios");
        assert!(
            done.findings[0].message.contains(why),
            "{:?}",
            done.findings
        );
    };
    // Permission to press would not help, so neither `press` nor the `a` key speaks of it.
    let cause = "the prebuilt host of `exact dev` lacks";
    quit(&folder, cause);
    folder.refuses("press ios more", cause);
    folder.refuses("press ios more", "exact press web");
    assert!(sharing.toggle_input().unwrap_err().contains(cause));
    folder.refuses("clock ios +5", "a person owns the app");
    let socket = folder.dir.path().join("quit");
    drop(UnixListener::bind(&socket).unwrap());
    sharing.opened(Some(socket));
    quit(&folder, "is not running");
    assert_eq!(folder.copies.load(Ordering::SeqCst), 0);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "opens a counter on the Simulator named by EXACT_SIM"]
fn commands_read_a_counter_on_the_simulator_around_a_reload() {
    let folder = Folder::new();
    let check_source = |line: u32| {
        let inspected = folder.passes("inspect ios count");
        assert_eq!(inspected["place"]["line"], line, "{inspected}");
        assert_eq!(inspected["styles"][0]["value"], "#123456ff", "{inspected}");
        let style = folder.passes("style ios count --property text_color");
        assert_eq!(style["origin"]["range"]["line"], line, "{style}");
        let found = folder.passes(&format!("lookup ios app.contract:{line}"));
        assert_eq!(found["nodes"][0]["test_id"], "count", "{found}");
    };
    let manifest = r#"{"app":{"id":"org.example.counter","name":"Counter"}}"#;
    std::fs::write(folder.dir.path().join("app.json"), manifest).unwrap();
    let mut ios = super::super::IosRunner::new(folder.dir.path().to_owned());
    ios.sharing = Some(folder.sharing());
    let sim = std::env::var("EXACT_SIM").unwrap();
    let host = ios.choose(Some(&sim), false, None).unwrap();
    ios.stamp_and_launch(host).unwrap();
    folder.shows(0);
    let line = APP.lines().position(|row| row.contains("text(")).unwrap() as u32 + 1;
    check_source(line);
    ios.sharing.as_mut().unwrap().toggle_input().unwrap();
    assert_eq!(folder.passes("press ios more")["through"], "platform");
    folder.shows(1);

    let pid = ios.launched_pid.unwrap();
    let edited = format!("\n{}", APP.replace("More", "Add one"));
    std::fs::write(folder.dir.path().join("app.contract"), edited).unwrap();
    ios.reload(None).unwrap();
    assert_eq!(folder.passes("show ios more")["texts"], json!(["Add one"]));
    folder.shows(1);
    check_source(line + 1);
    folder.passes("close ios");
    assert!(super::super::pid_alive(pid));

    // The key `i` gives the name back to the open app, and a new screen needs a new launch.
    let host = ios.choose(Some(&sim), false, None).unwrap();
    ios.stamp_and_launch(host).unwrap();
    assert_eq!(ios.launched_pid, Some(pid));
    folder.shows(1);
    let entry = folder.dir.path().join("app.contract");
    std::fs::write(entry, format!("{APP}      text \"Total\"\n")).unwrap();
    let host = ios.choose(Some(&sim), false, None).unwrap();
    ios.stamp_and_launch(host).unwrap();
    assert_ne!(ios.launched_pid, Some(pid));
    folder.shows(0);
    assert_eq!(folder.copies.load(Ordering::SeqCst), 0);
}

#[test]
fn mac_commands_share_the_running_app() {
    let folder = Folder::new();
    let mut sharing = Sharing::pair(&folder.parse("dev macos").1).unwrap().1;
    folder.open(&mut sharing, "mac", &app(3));
    assert_eq!(folder.passes("show macos count")["texts"], json!(["3"]));
    folder.refuses("press macos more", "permission");
    sharing.toggle_input().unwrap();
    folder.refuses("press macos more --action archive", "archive");
    assert_eq!(folder.passes("show macos count")["texts"], json!(["3"]));
    assert_eq!(folder.passes("press macos more")["through"], "platform");
    sharing.toggle_input().unwrap();
    folder.refuses("type macos name hello", "permission");
    folder.refuses("type macos name --text hello", "permission");
    folder.passes("inspect macos count");
    folder.passes("requests macos");
    folder.passes("close macos");
    let mut sharing = Sharing::pair(&folder.parse("dev macos --agent-input").1)
        .unwrap()
        .1;
    folder.open(&mut sharing, "updated", &app(8));
    folder.passes("press macos more");
    assert_eq!(folder.passes("show macos count")["texts"], json!(["9"]));
}

#[test]
fn the_m_key_shares_the_same_running_generation_without_a_build() {
    use super::super::{listener_socket, make_listener, InputWatch, MacosRunner};
    use std::process::{Command, Stdio};

    let folder = Folder::new();
    let mut runner = MacosRunner::new(folder.dir.path().to_owned());
    runner.sharing = Some(Sharing::pair(&folder.parse("dev").1).unwrap().1);
    runner.listener = make_listener(true).unwrap();
    let socket = listener_socket(&runner.listener).unwrap();
    listen(&socket, &app(9));
    runner.child = Some(Command::new("cat").stdin(Stdio::piped()).spawn().unwrap());
    runner.share();
    folder.passes("close macos");
    let detached = folder.exact("show macos count");
    assert!(
        detached.findings[0].message.contains("press m"),
        "{:?}",
        detached.findings
    );
    // Even a build that would fail must leave the running app available.
    std::fs::write(folder.dir.path().join("app.contract"), "invalid").unwrap();
    runner
        .launch(&mut InputWatch::new(folder.dir.path()))
        .unwrap();
    assert_eq!(folder.passes("show macos count")["texts"], json!(["9"]));
}

#[test]
fn positional_text_stays_private() {
    let folder = Folder::new();
    folder.passes("open /");
    let mut mac = Sharing::pair(&folder.parse("dev macos --agent-input").1)
        .unwrap()
        .1;
    folder.open(&mut mac, "mac", &app(1));
    for host in [None, Some("macos")] {
        let mut args = vec!["type".to_owned()];
        args.extend(host.map(String::from));
        args.extend(["pin", "sample secret", "--json"].map(String::from));
        let (_, request) =
            crate::parse::parse(&crate::grammar(), &args, folder.dir.path()).unwrap();
        assert_eq!(request.string("text"), Some("sample secret"));
        assert!(!request.argv.join(" ").contains("sample secret"));
        for refused in [false, true] {
            if refused {
                args.push("--unknown".into());
            }
            let envelope = crate::run(&args, folder.dir.path());
            assert_eq!(
                !envelope.findings.is_empty(),
                refused,
                "{:?}",
                envelope.findings
            );
            if refused {
                let span = envelope.findings[0].range.as_ref().unwrap();
                let command = envelope.receipt.argv.join(" ");
                assert_eq!(&command[span.start..span.end], "--unknown");
            }
            assert!(!serde_json::to_string(&envelope)
                .unwrap()
                .contains("sample secret"));
        }
    }
}

#[test]
fn two_shared_apps_need_a_host() {
    let folder = Folder::new();
    let (mut ios, mut mac) = Sharing::pair(&folder.parse("dev").1).unwrap();
    folder.open(&mut ios, "sim", &app(4));
    folder.open(&mut mac, "mac", &app(7));
    folder.shows(4);
    assert_eq!(folder.passes("show macos count")["texts"], json!(["7"]));
    for line in [
        "show count",
        "press more",
        "type pin value",
        "inspect count",
        "requests",
    ] {
        let done = folder.exact(line);
        assert!(
            done.findings
                .iter()
                .any(|d| d.message.contains("ios or macos")),
            "{line}: {:?}",
            done.findings
        );
    }
}
