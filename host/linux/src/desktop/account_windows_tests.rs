use super::super::browser::{self, Route};
use super::super::tests::{config, granted};
use super::*;
use crate::desktop::close_tests::window_tests::{showing, until};
use crate::desktop::layers::tests::{alone, labelled};
use exact_auth_test_idp::Call;
use exact_secrets::OAuthMemoryStore;
use std::cell::OnceCell;
use std::sync::Mutex;

/// Each window names its page and its notes after its own address. `last` is a read that the test
/// answers, and the guard of a note lets in only a person who is signed in.
const NOTES: &str = r#"routes nav:
  home "/"
  more "/more"
  note "/note/:id" window=single:
    when signedIn else redirect home
type Note = { id: string, title: string }
type Account = { state: string, subject: string, error: string }
type AuthOutcome = { ok: bool, code: string, message: string, retryable: bool }
type Item = { name: string }
source last(page: string) -> Item:
  url "http://127.0.0.1:8787/api/app/last/{page}"
  header "Authorization" "Bearer {secret:auth.access_token}"
source send(page: string) -> Item:
  method "POST"
  url "http://127.0.0.1:8787/api/app/send/{page}"
  header "Authorization" "Bearer {secret:auth.access_token}"
  body json
collection notes: Note key id origin:
  order (id)
  partition account keep-sealed
component Notebook:
  state made = 0
  state asked = false
  resource account = exactAccount() as shape Account
  derive signedIn = account.state == "signed-in"
  derive page = top(nav).name
  resource item = last(page) when signedIn && asked as shape Item else empty(name="")
  mutation sent as shape Item
  mutation signInAttempt as shape AuthOutcome
  mutation signOutAttempt as shape AuthOutcome
  derive answer = match sent { case some(r) => r.name, case none => "" }
  action signIn:
    send signInAttempt = exactSignIn()
  action signOut:
    send signOutAttempt = exactSignOut()
  action add:
    let next = made + 1
    made = next
    write notes.add(Note(title=`${top(nav).url} ${next}`))
  action ask:
    asked = true
    send sent = send(page)
  action more:
    openWindow(path("more"), reuse=false)
  action note:
    openWindow(path("note", "1"), reuse=false)
  action other:
    openWindow(path("note", "2"))
  action leave:
    close()
  view:
    column:
      text `Page ${top(nav).url}`
      text (signedIn ? account.subject : "Nobody")
      text `Made ${made}`
      text `Read ${item.name}`
      text `Sent ${answer}`
      button "Sign in" press=signIn
      button "Sign out" press=signOut
      button "Add" press=add
      button "Ask" press=ask
      button "More" press=more
      button "Note" press=note
      button "Other" press=other
      button "Leave" press=leave
      if signedIn:
        list virtualized=true height=200 estimated-item-height=24:
          for n in notes:
            row height=24:
              text n.title
"#;

/// The windows of the app, the oldest first.
#[derive(Clone, Default)]
struct Windows(Rc<RefCell<Vec<Window>>>);

impl Windows {
    /// The window that opens next, on `page`.
    async fn next(&self, page: &str) -> Window {
        let new = || {
            let mut windows = showing(page).into_iter();
            windows.find(|window| !self.0.borrow().contains(window))
        };
        until(page, || new().is_some()).await;
        let window = new().unwrap();
        self.0.borrow_mut().push(window.clone());
        window
    }
}

fn has(window: &Window, text: &str) -> bool {
    labelled(window.upcast_ref(), text).is_some()
}

async fn shows(windows: &[&Window], texts: &[&str]) {
    for window in windows {
        for text in texts {
            until(text, || has(window, text)).await;
        }
    }
}

async fn press(window: &Window, button: &str) {
    until(button, || has(window, button)).await;
    click(window, button);
}

fn click(window: &Window, button: &str) {
    let label = labelled(window.upcast_ref(), button).unwrap();
    let button = label.ancestor(Button::static_type()).unwrap();
    button.downcast::<Button>().unwrap().emit_clicked();
}

/// The next `count` requests of the app.
async fn requests(service: &Receiver<Call>, count: usize) -> Vec<Call> {
    let calls = RefCell::new(Vec::new());
    until("the requests", || {
        calls.borrow_mut().extend(service.try_iter());
        calls.borrow().len() == count
    })
    .await;
    calls.into_inner()
}

const JSON: &str = "Content-Type: application/json\r\n";

async fn use_windows(service: Receiver<Call>, app: Rc<App>) {
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    shows(&[&first, &second], &["Nobody"]).await;

    // One sign-in reaches both, and each window shows what another one saves.
    press(&first, "Sign in").await;
    shows(&[&first, &second], &["north", "Page /"]).await;
    press(&first, "Add").await;
    shows(&[&first, &second], &["/ 1"]).await;
    press(&first, "Note").await;
    let third = windows.next("Page /note/1").await;
    press(&third, "Add").await;
    shows(&[&first, &second, &third], &["north", "/ 1", "/note/1 1"]).await;

    // The route has a single window, which another one sends to its next page.
    press(&first, "Other").await;
    shows(&[&third], &["Page /note/2", "/note/1 1"]).await;
    press(&third, "Add").await;
    shows(&[&first, &second, &third], &["/note/2 2"]).await;
    assert_eq!(showing("Leave").len(), 3, "the note has one window");

    // Two presses before a frame save two notes. Another window shows a note once it is saved.
    click(&third, "Add");
    click(&third, "Add");
    shows(&[&first], &["/note/2 3", "/note/2 4"]).await;

    // Two windows wait for a reply when the second signs out.
    press(&first, "Ask").await;
    press(&second, "Ask").await;
    let late = requests(&service, 4).await;
    press(&second, "Sign out").await;
    let all = [&first, &second, &third];
    shows(&all, &["Nobody", "Page /"]).await;
    for call in late {
        assert_eq!(call.account.as_deref(), Some("north"));
        call.answer("200 OK", JSON, r#"{"name":"late"}"#);
    }
    // A page that the next person asks for opens, and nothing of the last one is in any window.
    press(&second, "More").await;
    let fourth = windows.next("Page /more").await;
    let all = [&first, &second, &third, &fourth];
    press(&third, "Sign in").await;
    shows(&all, &["south"]).await;
    for window in all {
        for old in ["/ 1", "/note/1 1", "/note/2 4", "Read late", "Sent late"] {
            assert!(!has(window, old), "{old} is still in a window");
        }
    }

    // The window that signed in closes, and the others stay signed in.
    press(&third, "Leave").await;
    until("the closed window", || !third.is_visible()).await;
    press(&first, "Ask").await;
    for call in requests(&service, 2).await {
        assert_eq!(call.account.as_deref(), Some("south"));
        call.answer("200 OK", JSON, r#"{"name":"new"}"#);
    }
    shows(&[&first], &["south", "Read new", "Sent new"]).await;
    shows(&[&second, &fourth], &["south"]).await;
    for window in [&first, &second, &fourth] {
        press(window, "Leave").await;
    }

    // The login stays, and the sign-out lost no note of the first person.
    until("the next launch", || app.launches.get() == 2).await;
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    shows(&[&first], &["south"]).await;
    press(&first, "Sign out").await;
    shows(&[&first], &["Nobody"]).await;
    press(&first, "Sign in").await;
    let notes = ["/ 1", "/note/1 1", "/note/2 2", "/note/2 3", "/note/2 4"];
    shows(&[&first], &["north"]).await;
    shows(&[&first], &notes).await;

    // The server ends the login, and the next request finds out.
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    shows(&[&second], &notes).await;
    let provider = &app.fixture.get().unwrap().provider;
    provider.revoke_refresh();
    provider.expire_access();
    press(&first, "Ask").await;
    shows(&[&first, &second], &["Nobody", "Page /"]).await;
    for window in [&first, &second] {
        assert!(!notes.iter().any(|note| has(window, note)));
        press(window, "Leave").await;
    }
}

/// The window that signed in closes while the partition of the account opens.
async fn close_early(starts: Receiver<Sender<()>>, app: Rc<App>) {
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    press(&first, "Sign in").await;
    let start = OnceCell::new();
    until("the partition", || {
        starts.try_recv().map(|next| start.set(next)).is_ok()
    })
    .await;
    assert_eq!(app.front.upgrade().as_ref(), Some(&first));
    first.close();
    until("the closed window", || !first.is_visible()).await;
    assert_eq!(app.front.upgrade().as_ref(), Some(&second));
    start.into_inner().unwrap().send(()).unwrap();
    shows(&[&second], &["north", "Page /"]).await;
    press(&second, "Add").await;
    shows(&[&second], &["/ 1"]).await;
    assert_eq!(app.launches.get(), 1);
    press(&second, "Leave").await;
}

/// A window closes while its request writes. Another person signs in before the reply comes.
async fn close_waiting(service: Receiver<Call>) {
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    press(&first, "Sign in").await;
    shows(&[&first], &["north"]).await;
    press(&first, "Add").await;
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    shows(&[&first, &second], &["north", "/ 1"]).await;
    press(&second, "Ask").await;
    let calls = requests(&service, 2).await;

    let gone = || {
        let old = ["north", "/ 1", "Page /more"];
        !second.is_visible() && !old.iter().any(|text| has(&second, text))
    };
    press(&second, "Leave").await;
    until("the closing window is empty", gone).await;
    press(&first, "Sign out").await;
    shows(&[&first], &["Nobody"]).await;
    assert!(gone(), "after the sign-out");
    press(&first, "Sign in").await;
    shows(&[&first], &["south"]).await;
    assert!(gone(), "after the next sign-in");
    let open = || Window::list_toplevels().contains(second.upcast_ref());
    assert!(open(), "the window waits for its reply");

    for call in calls {
        call.answer("200 OK", JSON, r#"{"name":"late"}"#);
    }
    until("the reply", || !open()).await;
    shows(&[&first], &["south"]).await;
    press(&first, "Leave").await;
}

/// The app ends with two windows open, and both come back until a person signs out.
async fn come_back(app: Rc<App>) {
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    press(&first, "Sign in").await;
    shows(&[&first], &["north"]).await;
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    press(&first, "Add").await;
    shows(&[&first], &["Made 1"]).await;
    press(&second, "Add").await;
    press(&second, "Add").await;
    shows(&[&second], &["Made 2"]).await;
    let folder = app.data.get().unwrap().join("windows");
    let records = [(folder.join("0"), "made=1"), (folder.join("1"), "made=2")];
    for (path, made) in &records {
        let read = || std::fs::read(path).unwrap_or_default();
        until(made, || String::from_utf8_lossy(&read()).contains(made)).await;
        // As if the app had ended now.
        app.records.borrow_mut().push((path.clone(), read()));
    }
    press(&second, "Leave").await;
    until("the closed window", || !second.is_visible()).await;
    press(&first, "Leave").await;

    until("the next launch", || app.launches.get() == 2).await;
    let windows = Windows::default();
    let second = windows.next("Page /more").await;
    let first = windows.next("Page /").await;
    shows(&[&second], &["north", "Made 2"]).await;
    shows(&[&first], &["north", "Made 1"]).await;
    press(&first, "Sign out").await;
    shows(&[&first, &second], &["Nobody", "Page /", "Made 0"]).await;
    let gone = || records.iter().all(|(path, _)| !path.exists());
    until("the records to end", gone).await;
    press(&second, "Sign in").await;
    shows(&[&first, &second], &["south", "Page /", "Made 0"]).await;
    press(&second, "Leave").await;
    press(&first, "Leave").await;
}

/// A window closes while its request writes, and then the other one. Only the last one to close comes
/// back, and after `sign_out` nothing of the person before.
async fn close_both(service: Receiver<Call>, app: Rc<App>, sign_out: bool) {
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    press(&first, "Sign in").await;
    shows(&[&first], &["north"]).await;
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    press(&second, "Add").await;
    press(&second, "Add").await;
    shows(&[&second], &["Made 2"]).await;
    press(&second, "Ask").await;
    let calls = requests(&service, 2).await;
    let record = app.data.get().unwrap().join("windows/1");
    until("the record", || record.exists()).await;

    press(&second, "Leave").await;
    until("the closing window", || !second.is_visible()).await;
    if sign_out {
        press(&first, "Sign out").await;
        shows(&[&first], &["Nobody"]).await;
        assert!(!record.exists(), "a record outlived the sign-out");
        press(&first, "Sign in").await;
    }
    let person = if sign_out { "south" } else { "north" };
    shows(&[&first], &[person]).await;
    press(&first, "Add").await;
    shows(&[&first], &["Made 1"]).await;
    press(&first, "Leave").await;
    until("the last window", || !first.is_visible()).await;
    let open = || Window::list_toplevels().contains(second.upcast_ref());
    assert!(open(), "the window waits for its reply");
    for call in calls {
        call.answer("200 OK", JSON, r#"{"name":"late"}"#);
    }

    until("the next launch", || app.launches.get() == 2).await;
    until("a window", || !showing("Leave").is_empty()).await;
    let back = showing("Leave").remove(0);
    shows(&[&back], &[person, "Page /", "Made 1"]).await;
    assert_eq!(showing("Leave").len(), 1, "one window comes back");
    press(&back, "Leave").await;
}

/// The window closes before it shows that nobody is signed in.
async fn sign_out_and_close(app: Rc<App>) {
    let first = Windows::default().next("Page /").await;
    press(&first, "Sign in").await;
    shows(&[&first], &["north"]).await;
    press(&first, "Add").await;
    shows(&[&first], &["Made 1"]).await;
    let record = app.data.get().unwrap().join("windows/0");
    until("the record", || record.exists()).await;
    click(&first, "Sign out");
    first.close();
    until("the next launch", || app.launches.get() == 2).await;
    let first = Windows::default().next("Page /").await;
    shows(&[&first], &["Nobody", "Made 0"]).await;
    press(&first, "Leave").await;
}

/// A reply of the browser, as the desktop delivers it.
fn replied(url: &str, person: &str) -> String {
    let step = SignInStep::Authorize { url: url.into() };
    match granted(&step, person) {
        Ok(Proof::Callback(reply)) => reply,
        _ => panic!("no reply"),
    }
}

/// The window that asked the browser closes before the person has answered there.
async fn close_asking(asked: Receiver<String>, app: Rc<App>) {
    let windows = Windows::default();
    let first = windows.next("Page /").await;
    press(&first, "More").await;
    let second = windows.next("Page /more").await;
    let url = || {
        let url = OnceCell::new();
        async {
            until("the browser", || {
                asked.try_recv().map(|next| url.set(next)).is_ok()
            })
            .await;
            url.into_inner().unwrap()
        }
    };
    press(&first, "Sign in").await;
    let late = url().await;
    first.close();
    let open = || Window::list_toplevels().contains(first.upcast_ref());
    until("the end of the window", || !open()).await;
    let route = app.route.get().unwrap();
    assert!(!route.deliver(&replied(&late, "north")), "a late reply");

    press(&second, "Sign in").await;
    let next = url().await;
    assert!(route.deliver(&replied(&next, "south")));
    shows(&[&second], &["south", "Page /"]).await;
    press(&second, "Leave").await;
}

/// What the hand knows of the app that runs beside it.
#[derive(Default)]
struct App {
    /// Where the account keeps its data.
    data: OnceCell<std::path::PathBuf>,
    /// Files that the next launch finds.
    records: RefCell<Vec<(std::path::PathBuf, Vec<u8>)>>,
    launches: Cell<u32>,
    fixture: OnceCell<fixture::Notebook>,
    /// What a second launch brings forward.
    front: Rc<glib::WeakRef<Window>>,
    /// Signs in through a browser, which `asks` stands for.
    route: OnceCell<Route>,
    asks: OnceCell<Sender<String>>,
}

/// Run `source` `times` over the same data, with `hand` beside it.
fn launched<H: Future<Output = ()> + 'static>(
    name: &str,
    source: String,
    times: u32,
    prepare: impl Fn(&mut Account) + 'static,
    hand: impl FnOnce(Receiver<Call>, Rc<App>) -> H,
) {
    let (service, calls) = std::sync::mpsc::channel();
    let shown = Rc::<App>::default();
    let hand = hand(calls, shown.clone());
    alone(name, hand, move |name| {
        let manifest = include_str!("../../../../apps/notes/release/app.json");
        let fixture = fixture::notebook_serving(service, &source, manifest, &[]).unwrap();
        let fixture = shown.fixture.get_or_init(|| fixture);
        let root = fixture.data.path();
        let auth = fixture.config.auth.clone();
        let (mut app, plan) =
            api::account::describe(root, fixture.config.envelope.clone(), auth, false).unwrap();
        app.name = name;
        let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
        let people = Arc::new(Mutex::new(vec!["north", "south", "north"].into_iter()));
        for launch in 1..=times {
            shown.launches.set(launch);
            let (mut account, heard) = Account::new(config(fixture), &plan, false);
            prepare(&mut account);
            (shown.data).get_or_init(|| account.config.base.clone());
            for (path, record) in shown.records.take() {
                std::fs::write(path, record).map_err(|e| e.to_string())?;
            }
            let store = store.clone();
            let open = move |_| Ok((store, ()));
            let setup = |_: &mut Options, window: &Window| {
                keep_front(window, &shown.front);
                if let Some(asks) = shown.asks.get().cloned() {
                    let auth = fixture.config.auth.clone();
                    let route = || Route::new("dev.exact.account", auth, api::account::decode);
                    let route = shown.route.get_or_init(route).clone();
                    let (notices, heard) = unbounded();
                    let over = Rc::new(window.downgrade());
                    drop(browser::listen(over, shown.front.clone(), heard));
                    let authorize: Authorize = Arc::new(move |step, cancel| {
                        let SignInStep::Authorize { url } = step else {
                            panic!("Notes signs in through the browser")
                        };
                        let open = || {
                            asks.send(url.clone()).unwrap();
                            Ok(())
                        };
                        let reply = route.wait(url, &notices, cancel, open);
                        reply.map(Proof::Callback)
                    });
                    return Ok((Answers::default(), authorize));
                }
                let people = people.clone();
                let authorize: Authorize = Arc::new(move |step, _| {
                    let person = people.lock().unwrap().next().unwrap();
                    granted(step, person)
                });
                Ok((Answers::default(), authorize))
            };
            account.run::<false, _, _, _>(heard, &app, &plan, LaunchUrl::default(), open, setup)?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "requires a GTK display"]
fn the_windows_of_an_account_sign_in_and_out_together() {
    launched(
        "account::several::tests::the_windows_of_an_account_sign_in_and_out_together",
        NOTES.into(),
        2,
        |_| {},
        use_windows,
    );
}

/// The same hand refuses an app whose sign-out tells only one window.
#[test]
#[ignore = "requires a GTK display"]
#[should_panic = "status.success()"]
fn seeded_a_sign_out_that_one_window_hears_is_refused() {
    launched(
        "account::several::tests::seeded_a_sign_out_that_one_window_hears_is_refused",
        NOTES.into(),
        2,
        |account| account.seed = Seed::TellsOne,
        use_windows,
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn an_account_opens_without_the_window_that_signed_in() {
    let (begins, starts) = mpsc::channel();
    let gate: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let (start, started) = mpsc::channel();
        if begins.send(start).is_ok() {
            let _ = started.recv();
        }
    });
    launched(
        "account::several::tests::an_account_opens_without_the_window_that_signed_in",
        NOTES.into(),
        1,
        move |account| account.opens = gate.clone(),
        |_, app| close_early(starts, app),
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn a_window_that_closes_waits_for_its_reply_out_of_sight() {
    launched(
        "account::several::tests::a_window_that_closes_waits_for_its_reply_out_of_sight",
        NOTES.into(),
        1,
        |_| {},
        |service, _| close_waiting(service),
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn the_windows_of_an_account_come_back_until_a_sign_out() {
    launched(
        "account::several::tests::the_windows_of_an_account_come_back_until_a_sign_out",
        keeping(),
        2,
        |_| {},
        |_, app| come_back(app),
    );
}

fn keeping() -> String {
    NOTES.replacen("state made = 0", "state made = 0 restore", 1)
}

#[test]
#[ignore = "requires a GTK display"]
fn only_the_last_window_to_close_comes_back() {
    launched(
        "account::several::tests::only_the_last_window_to_close_comes_back",
        keeping(),
        2,
        |_| {},
        |service, app| close_both(service, app, false),
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn a_sign_out_forgets_a_window_that_waits_to_close() {
    launched(
        "account::several::tests::a_sign_out_forgets_a_window_that_waits_to_close",
        keeping(),
        2,
        |_| {},
        |service, app| close_both(service, app, true),
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn a_sign_out_forgets_the_window_that_closes_with_it() {
    launched(
        "account::several::tests::a_sign_out_forgets_the_window_that_closes_with_it",
        keeping(),
        2,
        |account| {
            let record = account.config.base.join("windows/0");
            assert!(!record.exists(), "a record outlived the sign-out");
        },
        |_, app| sign_out_and_close(app),
    );
}

#[test]
#[ignore = "requires a GTK display"]
fn a_browser_sign_in_ends_with_its_window() {
    let (asks, asked) = mpsc::channel();
    launched(
        "account::several::tests::a_browser_sign_in_ends_with_its_window",
        NOTES.into(),
        1,
        |_| {},
        move |_, app| {
            assert!(app.asks.set(asks).is_ok());
            close_asking(asked, app)
        },
    );
}

#[test]
fn a_cancelled_browser_sign_in_takes_no_reply() {
    let auth = fixture::notebook(fixture::NOTES).unwrap().config.auth;
    let back = auth.callback_uri.clone();
    let route = Route::new("dev.exact.account", auth, api::account::decode);
    let (notices, _heard) = unbounded();
    let refused = |reply| matches!(reply, Err(AuthError::AccessDenied));
    let url = |state: &str| format!("https://notes.example/?state={state}");
    let reply = |state: &str| format!("{back}?code=1&state={state}");

    let cancel = Cancellable::new();
    let ended = route.wait(&url("a"), &notices, &cancel, || {
        cancel.cancel();
        assert!(!route.deliver(&reply("a")), "a late reply");
        Ok(())
    });
    assert!(refused(ended));
    // The window can close before the browser opens.
    let ended = route.wait(&url("b"), &notices, &cancel, || {
        panic!("the browser opened")
    });
    assert!(refused(ended) && !route.deliver(&reply("b")));

    // An attempt that ends later leaves the next one alone.
    let first = Cancellable::new();
    let ended = route.wait(&url("c"), &notices, &first, || {
        let next = route.wait(&url("d"), &notices, &Cancellable::new(), || {
            first.cancel();
            assert!(!route.deliver(&reply("c")) && route.deliver(&reply("d")));
            Ok(())
        });
        assert_eq!(next.ok(), Some(reply("d")));
        Ok(())
    });
    assert!(refused(ended));
}
