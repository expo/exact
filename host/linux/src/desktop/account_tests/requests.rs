//! The reads, writes, pictures and motion of an app beside its account (LLP 1231.000 D24).
use super::*;
use exact_auth_test_idp::Call;

const WAIT: Duration = Duration::from_secs(8);
/// Long enough to see a request that must not come, if the window sends one.
const QUIET: Duration = Duration::from_millis(150);
const READS: usize = 6;

/// Notes with six reads of a page, two writes, six pictures, and a read that no sign-in guards.
fn source() -> String {
    fixture::NOTES
        .replacen(
            "collection notes",
            r#"type Item = { name: string }

source item(id: string) -> Item:
  url "http://127.0.0.1:8787/api/app/items/{id}"
  header "Authorization" "Bearer {secret:auth.access_token}"

source add(name: string) -> Item:
  method "POST"
  url "http://127.0.0.1:8787/api/app/items"
  header "Authorization" "Bearer {secret:auth.access_token}"
  body json

source photo(id: string) -> Image:
  url "http://127.0.0.1:8787/api/app/photos/{id}"
  header "Authorization" "Bearer {secret:auth.access_token}"

collection notes"#,
            1,
        )
        .replacen(
            "  resource wall",
            r#"  state page = "a"
  state seen = ""
  derive ids = ["1", "2", "3", "4", "5", "6"].map(n => page + n)
  derive shown = account.state == "signed-in" && page != "p" ? ids : []
  derive pictured = account.state == "signed-in" && page == "p" ? ids : []
  resource items = item(id) for id in shown
  resource photos = photo(id) for id in pictured
  resource always = item("always")
  mutation first as shape Item
  mutation second as shape Item
  derive firstSaid = match first { case some(r) => r.name, case none => "" }
  derive secondSaid = match second { case some(r) => r.name, case none => "" }
  derive firstWhy = match failure(first) { case some(f) => "failed", case none => "" }
  derive said = ids.map((id, i) => items.at(i)?.name ?? "").join("|")
  action turn:
    page = "b"
  action picture:
    page = "p"
  action sendFirst:
    send first = add("one")
  action sendSecond:
    send second = add("two")
  resource wall"#,
            1,
        )
        .replacen(
            "    column gap=8:\n",
            r#"    column gap=8:
      button `Items ${said}` press=turn
      button "Pictures" press=picture
      button `First ${firstSaid}${firstWhy}` press=sendFirst
      button `Second ${secondSaid}` press=sendSecond
      for id, i in pictured key=id:
        image (photos.at(i)?.src ?? "") alt=id width=16 height=16
"#,
            1,
        )
}

/// What the provider passes on of the app's own requests.
struct Calls(Receiver<Call>);

struct App {
    fixture: fixture::Notebook,
    calls: Calls,
    store: Arc<SharedStore<OAuthMemoryStore>>,
}

fn app() -> App {
    let (service, calls) = mpsc::channel();
    let manifest = include_str!("../../../../../apps/notes/release/app.json");
    App {
        fixture: fixture::notebook_serving(service, &source(), manifest, &[]).unwrap(),
        calls: Calls(calls),
        store: Arc::new(SharedStore::new(OAuthMemoryStore::new())),
    }
}

type Join = Box<dyn FnOnce() -> Result<(), String>>;

impl App {
    /// A window whose sign-ins choose `accounts` in turn.
    fn open(&self, accounts: &[&'static str]) -> (Window, Frame) {
        let accounts = Mutex::new(accounts.to_vec());
        let authorize: Authorize = Arc::new(move |step, _| {
            let account = accounts.lock().unwrap().remove(0);
            granted(step, account)
        });
        let answers = Answers {
            pictures: Some(Box::new(reads::Reads::open)),
            ..Default::default()
        };
        let (input, mut pages, join) = answering::<false>(
            &self.fixture,
            &self.store,
            authorize,
            false,
            |_| {},
            answers,
        );
        let outside = page(&mut pages);
        let join = Box::new(join);
        (Window { input, pages, join }, outside)
    }
}

impl Calls {
    /// The next request but the read that no sign-in guards, which this answers.
    fn next(&self, wait: Duration) -> Option<Call> {
        loop {
            let call = self.0.recv_timeout(wait).ok()?;
            assert!(
                call.account.is_some(),
                "{} left without an account",
                call.path
            );
            if call.path != "/api/app/items/always" {
                return Some(call);
            }
            call.answer("200 OK", "", r#"{"name":"always"}"#);
        }
    }

    #[track_caller]
    fn call(&self) -> Call {
        self.next(WAIT).expect("a request")
    }

    fn quiet(&self) {
        if let Some(call) = self.next(QUIET) {
            panic!("{} {} was sent", call.method, call.path);
        }
    }

    /// Answer the reads of `page` with their own names.
    fn answer_page(&self, page: &str, account: &str) {
        let mut asked: Vec<_> = (0..READS)
            .map(|_| {
                let call = self.call();
                assert_eq!(
                    (call.method.as_str(), call.account.as_deref()),
                    ("GET", Some(account))
                );
                let id = call.path.rsplit('/').next().unwrap().to_owned();
                call.answer("200 OK", "", &format!(r#"{{"name":"{id}"}}"#));
                id
            })
            .collect();
        asked.sort();
        let expected: Vec<_> = (1..=READS).map(|n| format!("{page}{n}")).collect();
        assert_eq!(asked, expected);
    }
}

struct Window {
    input: Sender<Action>,
    pages: Pages,
    join: Join,
}

impl Window {
    fn press(&mut self, frame: &Frame, name: &str) {
        self.input
            .send(Action::Presented(frame.receipt.id))
            .unwrap();
        self.input
            .send(Action::Press(target(frame, name).unwrap()))
            .unwrap();
    }

    fn until(&mut self, name: &str) -> Frame {
        wait_for(&self.input, &mut self.pages, |f| target(f, name).is_some())
    }

    /// The page of `account` once its first reads are all on it.
    fn account(&mut self, account: &str) -> Frame {
        let profile = format!("Profile {account}");
        wait_for(&self.input, &mut self.pages, |f| {
            target(f, PAGE_A).is_some() && target(f, &profile).is_some()
        })
    }

    fn end(self) {
        self.input.send(Action::End).unwrap();
        (self.join)().unwrap();
    }
}

fn posted(call: &Call, account: &str, name: &str) {
    assert_eq!(
        (call.method.as_str(), call.path.as_str()),
        ("POST", "/api/app/items")
    );
    assert_eq!(call.account.as_deref(), Some(account));
    let body: serde_json::Value = serde_json::from_slice(&call.body).unwrap();
    assert_eq!(body, serde_json::json!({ "name": name }));
}

const PAGE_A: &str = "Items a1|a2|a3|a4|a5|a6";
const PAGE_B: &str = "Items b1|b2|b3|b4|b5|b6";

/// The app's reads and writes carry the token of the account. Writes go one at a time, and one
/// refresh serves every request that the provider answered with 401.
#[test]
fn an_account_reads_and_writes_and_refreshes_once() {
    let app = app();
    let (mut window, outside) = app.open(&["north"]);
    window.press(&outside, "Sign in");
    app.calls.answer_page("a", "north");
    let shown = window.account("north");

    window.press(&shown, "First ");
    window.press(&shown, "Second ");
    let first = app.calls.call();
    posted(&first, "north", "one");
    app.calls.quiet();
    first.answer("200 OK", "", r#"{"name":"saved one"}"#);
    let second = app.calls.call();
    posted(&second, "north", "two");
    second.answer("200 OK", "", r#"{"name":"saved two"}"#);
    let shown = wait_for(&window.input, &mut window.pages, |f| {
        target(f, "First saved one").is_some() && target(f, "Second saved two").is_some()
    });

    app.fixture.provider.expire_access();
    window.press(&shown, PAGE_A);
    app.calls.answer_page("b", "north");
    let shown = window.until(PAGE_B);
    assert_eq!(app.fixture.provider.refreshes(), 1);

    // A write that the provider refused for its token is sent once more, after one refresh.
    app.fixture.provider.expire_access();
    window.press(&shown, "First saved one");
    let again = app.calls.call();
    posted(&again, "north", "one");
    again.answer("200 OK", "", r#"{"name":"again"}"#);
    window.until("First again");
    assert_eq!(app.fixture.provider.refreshes(), 2);
    app.calls.quiet();
    window.end();
}

/// A write that waits when the person signs out is never sent, and the answer to the one on the
/// wire reaches nobody. Neither holds up the next account.
#[test]
fn signing_out_in_the_middle_of_a_write_sends_nothing_more() {
    let app = app();
    let (mut window, outside) = app.open(&["north", "south"]);
    window.press(&outside, "Sign in");
    app.calls.answer_page("a", "north");
    let shown = window.account("north");
    window.press(&shown, "First ");
    window.press(&shown, "Second ");
    let held = app.calls.call();
    posted(&held, "north", "one");

    window.press(&shown, "Sign out");
    let outside = window.until("Sign in");
    app.calls.quiet();
    window.press(&outside, "Sign in");
    app.calls.answer_page("a", "south");
    let shown = window.account("south");
    window.press(&shown, "Second ");
    let next = app.calls.call();
    posted(&next, "south", "two");
    held.answer("200 OK", "", r#"{"name":"of north"}"#);
    next.answer("200 OK", "", r#"{"name":"of south"}"#);
    let shown = window.until("Second of south");
    assert!(
        target(&shown, "First ").is_some(),
        "an answer of the last account"
    );
    app.calls.quiet();
    window.end();
}

/// The window closes once the write on the wire has its answer.
#[test]
fn closing_lets_a_write_end() {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let app = app();
    let (mut window, outside) = app.open(&["north"]);
    window.press(&outside, "Sign in");
    app.calls.answer_page("a", "north");
    let shown = window.account("north");
    window.press(&shown, "First ");
    let call = app.calls.call();
    let answered = Arc::new(AtomicBool::new(false));
    let seen = answered.clone();
    let server = std::thread::spawn(move || {
        std::thread::sleep(QUIET);
        seen.store(true, SeqCst);
        call.answer("200 OK", "", r#"{"name":"late"}"#);
    });
    window.end();
    assert!(answered.load(SeqCst), "the window left its write");
    server.join().unwrap();
}

/// Four pictures are on the wire when the person signs out. The two in the queue hold a token
/// that was filled before, and must not take it out.
#[test]
fn signing_out_drops_the_pictures_that_wait() {
    let app = app();
    let (mut window, outside) = app.open(&["north", "south"]);
    window.press(&outside, "Sign in");
    app.calls.answer_page("a", "north");
    let shown = window.account("north");
    window.press(&shown, "Pictures");
    let held: Vec<_> = (0..4).map(|_| app.calls.call()).collect();
    assert!(held
        .iter()
        .all(|call| call.path.starts_with("/api/app/photos/p")));
    window.press(&shown, "Sign out");
    let outside = window.until("Sign in");
    for call in held {
        call.answer("404 Not Found", "", "");
    }
    app.calls.quiet();
    window.press(&outside, "Sign in");
    let south = app.calls.call();
    assert_eq!(south.account.as_deref(), Some("south"));
    drop(south);
    window.end();
}

/// A redirect is an answer like any other status. Nothing follows it, with or without the token.
#[test]
fn a_redirect_takes_no_token_to_another_origin() {
    let elsewhere = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    elsewhere.set_nonblocking(true).unwrap();
    let address = elsewhere.local_addr().unwrap();
    for (status, asks) in [
        ("302 Found", PAGE_A),
        ("307 Temporary Redirect", PAGE_A),
        ("302 Found", "Pictures"),
        ("307 Temporary Redirect", "Pictures"),
    ] {
        let app = app();
        let location = format!("Location: http://{address}/taken\r\n");
        let (mut window, outside) = app.open(&["north"]);
        window.press(&outside, "Sign in");
        app.calls.answer_page("a", "north");
        let shown = window.account("north");
        window.press(&shown, "First ");
        app.calls.call().answer(status, &location, "");
        let shown = window.until("First failed");
        window.press(&shown, asks);
        for _ in 0..READS {
            app.calls.call().answer(status, &location, "");
        }
        app.calls.quiet();
        window.end();
        let visit = elsewhere.accept().map(|_| ()).map_err(|e| e.kind());
        assert_eq!(visit, Err(std::io::ErrorKind::WouldBlock), "{status}");
    }
}

/// The window compares the issuer with the address that leaves, not with the one in the plan.
#[test]
fn a_token_leaves_only_for_the_issuer() {
    let app = app();
    let (mut window, outside) = app.open(&["north"]);
    window.press(&outside, "Sign in");
    app.calls.answer_page("a", "north");
    window.account("north");
    window.end();

    let (mut channels, _pages) = origin::tests::channels(
        Default::default(),
        #[cfg(feature = "commands")]
        true,
    );
    let mut session = start(
        app.fixture.config,
        &app.store,
        Arc::new(|_, _| panic!("the account is signed in")),
        crate::desktop::screen::tests::facts::font(),
        &mut channels,
        (540, 480),
        false,
        Answers {
            pictures: Some(Box::new(reads::Reads::open)),
            ..Default::default()
        },
    )
    .unwrap();
    // The provider's next requests are those of page "a" again, then those after the change.
    let mut answered = 0;
    while session.born.is_none() || answered < READS {
        while let Some(call) = app.calls.next(Duration::ZERO) {
            call.answer("200 OK", "", r#"{"name":"a"}"#);
            answered += 1;
        }
        let _ = channels.events.recv_timeout(Duration::from_millis(20));
        session.settle().unwrap();
    }
    "http://127.0.0.1:1".clone_into(&mut session.issuer);
    for action in ["sendFirst", "turn", "picture"] {
        let engine = session.door.engine().unwrap();
        engine.engine_mut().act_by_name(action, &[]).unwrap();
        session.settle().unwrap();
        session.settle().unwrap();
        app.calls.quiet();
    }
}

/// The page outside and the page of the account both show what the package holds, and both give
/// the player what moves.
#[test]
fn an_account_window_shows_packaged_pictures_and_motion() {
    let shown = r#"    column gap=8:
      image "assets/still.png" alt="Still" width=8 height=8
      svg viewBox="0 0 8 8" width=8 height=8:
        rect x=0 y=0 width=8 height=8
      button "Fades" press=home opacity=(signedIn ? 1 : 0.5) transition="opacity 1s"
"#;
    let source = fixture::NOTES.replacen("    column gap=8:\n", shown, 1);
    let fixture = fixture::notebook(&source).unwrap();
    let root = fixture.data.path();
    std::fs::create_dir(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/still.png"), fixture::DOT).unwrap();
    let config = &fixture.config;
    let (envelope, auth) = (config.envelope.clone(), config.auth.clone());
    let (app, plan) = api::account::describe(root, envelope, auth, false).unwrap();
    let package = api::encode(&app, &plan).unwrap();
    let (app, _) = api::account::decode_with_plan::<true>(&package).unwrap();
    let answers = Answers {
        images: app.images.clone(),
        catalogue: vector::decode(&app).unwrap(),
        ..Default::default()
    };
    let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
    let authorize: Authorize = Arc::new(|step, _| north(step));
    let (input, mut pages, ended) =
        answering::<true>(&fixture, &store, authorize, false, |_| {}, answers);
    let whole = |frame: &Frame| {
        let controls = &frame.controls;
        controls.iter().any(|c| c.graphic.is_some())
            && controls.iter().any(|c| c.motion.is_some())
            && controls
                .iter()
                .filter_map(|c| c.photo.as_ref())
                .any(raster::Photo::ready)
    };
    let outside = wait_for(&input, &mut pages, whole);
    input.send(Action::Presented(outside.receipt.id)).unwrap();
    input
        .send(Action::Press(target(&outside, "Sign in").unwrap()))
        .unwrap();
    wait_for(&input, &mut pages, |f| {
        target(f, "Sign out").is_some() && whole(f)
    });
    input.send(Action::End).unwrap();
    ended().unwrap();
}

#[test]
fn seeded_https_account_rejects_another_profile_without_swallowing_a_refresh() {
    let reply = |status, body: &str| {
        profile(
            Reply::Response {
                status,
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            },
            "first",
        )
    };
    assert!(matches!(
        reply(401, ""),
        Reply::Response { status: 401, .. }
    ));
    assert!(matches!(
        reply(200, r#"{"subject":"first"}"#),
        Reply::Response { status: 200, .. }
    ));
    for body in [
        r#"{"subject":"other"}"#,
        r#"{"subject":"first","subject":"other"}"#,
        "{}",
        "",
    ] {
        assert!(matches!(reply(200, body), Reply::Failed { .. }));
    }
}
