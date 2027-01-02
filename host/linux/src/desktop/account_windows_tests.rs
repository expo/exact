use super::super::tests::{config, granted};
use super::*;
use crate::desktop::close_tests::window_tests::{showing, until};
use crate::desktop::layers::tests::{alone, labelled};
use exact_auth_test_idp::Call;
use exact_secrets::OAuthMemoryStore;
use std::sync::Mutex;

/// Each window names its page and its notes after its own address. `last` is a read that the test
/// answers, and the guard of a note lets in only a person who is signed in.
const NOTES: &str = r#"routes nav:
  home "/"
  more "/more"
  note "/note/:id":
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
  action leave:
    close()
  view:
    column:
      text `Page ${top(nav).url}`
      text (signedIn ? account.subject : "Nobody")
      text `Read ${item.name}`
      text `Sent ${answer}`
      button "Sign in" press=signIn
      button "Sign out" press=signOut
      button "Add" press=add
      button "Ask" press=ask
      button "More" press=more
      button "Note" press=note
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

async fn use_windows(service: Receiver<Call>, launches: Rc<Cell<u32>>) {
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

    // Two windows wait for a reply, and another one has just saved, when the second signs out.
    press(&first, "Ask").await;
    press(&second, "Ask").await;
    let late = requests(&service, 4).await;
    press(&third, "Add").await;
    shows(&[&third], &["/note/1 2"]).await;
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
        for old in ["/ 1", "/note/1 1", "/note/1 2", "Read late", "Sent late"] {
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
    until("the next launch", || launches.get() == 2).await;
    let first = Windows::default().next("Page /").await;
    shows(&[&first], &["south"]).await;
    press(&first, "Sign out").await;
    shows(&[&first], &["Nobody"]).await;
    press(&first, "Sign in").await;
    shows(&[&first], &["north", "/ 1", "/note/1 1", "/note/1 2"]).await;
    press(&first, "Leave").await;
}

/// Run the app twice over the same data, with `hand` beside it.
fn launched<H: Future<Output = ()> + 'static>(
    name: &str,
    seed: Seed,
    hand: impl FnOnce(Receiver<Call>, Rc<Cell<u32>>) -> H,
) {
    let (service, calls) = mpsc::channel();
    let launches = Rc::<Cell<u32>>::default();
    let count = launches.clone();
    alone(name, hand(calls, launches), move |name| {
        let manifest = include_str!("../../../../apps/notes/release/app.json");
        let fixture = fixture::notebook_serving(service, NOTES, manifest, &[]).unwrap();
        let root = fixture.data.path();
        let auth = fixture.config.auth.clone();
        let (mut app, plan) =
            api::account::describe(root, fixture.config.envelope.clone(), auth, false).unwrap();
        app.name = name;
        let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
        let people = Arc::new(Mutex::new(vec!["north", "south", "north"].into_iter()));
        for launch in 1..3 {
            count.set(launch);
            let (mut account, heard) = Account::new(config(&fixture), &plan, false);
            account.seed = seed;
            let store = store.clone();
            let open = move |_| Ok((store, ()));
            let setup = |_: &mut Options, _: &Window| {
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
        Seed::None,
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
        Seed::TellsOne,
        use_windows,
    );
}
