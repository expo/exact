//! The session actor of `app.ts`: the functions that `dataActor` names share one module.
use super::script_http_tests::{reported_of, HTTP};
use super::Dir;

const MANIFEST: &str = r#"{"app":{"id":"dev.exact.notes","name":"Notes"},
  "dataActor":{"scope":"session-reset","sources":["addNote","notes","session"]}}"#;

const APP: &str = r#"routes nav:
  home "/" Home
  notfound Home

component App:
  resource list = notes() as shape string else empty()
  mutation saved as shape number refreshes list
  mutation token as shape string
  mutation other as shape string
  mutation plain as shape string
  mutation guest as shape string then signOut
  action add:
    send saved = addNote("Milk")
  action spill:
    send saved = addNote("Salt")
  action login:
    send token = session("a")
  action join:
    send other = session("b")
  action leave:
    send guest = session("g")
  action load:
    send plain = plainly()
  action signOut:
    nav = reset(nav, path("home"))
  action change:
    nav = reset(nav, path("home"))
    send token = session("c")
  view:
    column:
      button("Add", press=add, testId="add")
      button("Spill", press=spill, testId="spill")
      button("Login", press=login, testId="login")
      button("Join", press=join, testId="join")
      button("Load", press=load, testId="load")
      button("Leave", press=leave, testId="leave")
      button("Sign out", press=signOut, testId="signOut")
      button("Change", press=change, testId="change")
      if failed(token):
        text "Signed out" testId="failed"
      if failed(other):
        text "Not joined" testId="notJoined"
      outlet

component Home:
  view:
    text "Home"
"#;

const SCRIPT: &str = r#"import { fetch } from "exact:http";
const url = "https://api.example.test";
const store = [];
let refresh, count = 0;
function addNote(text) {
  if (text === "Salt") Promise.reject(new Error("nobody waits"));
  return store.push(text);
}
function notes() { return store.join(", "); }
async function rotate() {
  const reply = await fetch(url + "/session", { method: "POST" });
  if (reply.status === 401) throw new Error("signed out");
  return reply.status + "/" + ++count;
}
async function session(who) {
  refresh ??= rotate().finally(() => { refresh = undefined; });
  return who + (await refresh);
}
async function plainly() {
  return (await fetch(url + "/plain", {})).status + "/" + store.length;
}
export { addNote, notes, session, plainly };
"#;

fn run(tests: &str) -> Vec<(String, usize, Vec<String>)> {
    reported_of(&[
        ("app.json", MANIFEST),
        ("app.contract", APP),
        ("app.ts", SCRIPT),
        ("grants.txt", "net.fetch https://api.example.test"),
        ("app.test.contract", tests),
    ])
}

fn passes(tests: &str, count: usize) {
    let rows = run(tests);
    assert_eq!(rows.len(), count, "{rows:?}");
    for row in &rows {
        assert!(row.2.is_empty(), "{row:?}");
    }
}

#[test]
fn the_sources_of_an_actor_share_their_module() {
    passes(
        r#"test "between calls":
  answer fetch "https://api.example.test/plain" with 200 "ok"
  expect state list == ""
  tap "add"
  expect state list == "Milk"
  tap "add"
  expect state list == "Milk, Milk"
  tap "load"
  expect state plain == "200/0"
  expect no failures
test "not between tests":
  expect state list == ""
"#,
        2,
    );
}

#[test]
fn a_request_belongs_to_the_actor_and_not_to_its_caller() {
    passes(
        r#"test "two callers":
  answer fetch "https://api.example.test/session" with 200 "ok"
  defer fetch "https://api.example.test/session"
  tap "login"
  tap "join"
  tap "add"
  expect state list == "Milk"
  expect state token == none
  expect fetch "https://api.example.test/session" times == 1
  release fetch "https://api.example.test/session"
  expect state token == "a200/1"
  expect state other == "b200/1"
  expect no failures
test "a cancelled caller":
  answer fetch "https://api.example.test/session" with 200 "ok"
  defer fetch "https://api.example.test/session"
  tap "login"
  tap "login"
  tap "join"
  answer fetch "https://api.example.test/session" with 500 "later"
  release fetch "https://api.example.test/session"
  expect state token == "a200/1"
  expect state other == "b200/1"
  expect fetch "https://api.example.test/session" times == 1
test "a refused refresh":
  answer fetch "https://api.example.test/session" with 401 "no"
  defer fetch "https://api.example.test/session"
  tap "login"
  tap "join"
  release fetch "https://api.example.test/session"
  expect tree has "failed"
  expect tree has "notJoined"
  expect no failures
test "a lost connection":
  fail fetch "https://api.example.test/session" times 1
  tap "login"
  expect tree has "failed"
  expect fetch "https://api.example.test/session" times == 1
"#,
        4,
    );
}

#[test]
fn a_reset_of_navigation_ends_the_actor() {
    passes(
        r#"test "with a request out":
  answer fetch "https://api.example.test/session" with 200 "ok"
  defer fetch "https://api.example.test/session"
  tap "add"
  tap "login"
  tap "signOut"
  expect tree has "failed"
  release fetch "https://api.example.test/session"
  expect state token == none
  tap "login"
  expect state token == "a200/1"
  expect fetch "https://api.example.test/session" times == 2
  tap "add"
  expect state list == "Milk"
test "an answer that comes with the reset":
  answer fetch "https://api.example.test/session" with 200 "ok"
  defer fetch "https://api.example.test/session"
  tap "leave"
  tap "join"
  release fetch "https://api.example.test/session"
  expect state guest == "g200/1"
  expect tree has "notJoined"
test "a call that had not started":
  answer fetch "https://api.example.test/plain" with 200 "ok"
  defer fetch "https://api.example.test/plain"
  tap "load"
  tap "add"
  tap "signOut"
  release fetch "https://api.example.test/plain"
  expect state plain == "200/0"
  expect state saved == none
  tap "add"
  expect state list == "Milk"
test "sent with the reset":
  answer fetch "https://api.example.test/session" with 200 "ok"
  tap "login"
  tap "login"
  expect state token == "a200/2"
  tap "change"
  expect state token == "c200/1"
test "sent with the reset while another function waits":
  answer fetch "https://api.example.test/" with 200 "ok"
  defer fetch "https://api.example.test/plain"
  tap "add"
  tap "load"
  tap "change"
  release fetch "https://api.example.test/plain"
  expect state token == "c200/1"
  tap "add"
  expect state list == "Milk"
"#,
        5,
    );
}

#[test]
fn another_function_keeps_the_actor_waiting() {
    passes(
        r#"test "its reply first":
  answer fetch "https://api.example.test/" with 200 "ok"
  defer fetch "https://api.example.test/"
  tap "login"
  tap "load"
  expect fetch "https://api.example.test/" times == 2
  release fetch "https://api.example.test/" times 1
  expect state token == none
  tap "add"
  expect state list == ""
  release fetch "https://api.example.test/" times 1
  expect state plain == "200/0"
  expect state token == "a200/1"
  expect state list == "Milk"
test "the other reply first":
  answer fetch "https://api.example.test/" with 200 "ok"
  defer fetch "https://api.example.test/session"
  defer fetch "https://api.example.test/plain"
  tap "login"
  tap "load"
  release fetch "https://api.example.test/plain"
  expect state plain == "200/0"
  expect state token == none
  release fetch "https://api.example.test/session"
  expect state token == "a200/1"
"#,
        2,
    );
}

#[test]
fn a_missing_request_names_an_error_that_belongs_to_no_call() {
    let rows = run(r#"test "a rejection":
  tap "spill"
  expect state list == "Salt"
  expect fetch "https://api.example.test/" times == 1
"#);
    let [failure] = rows[0].2.as_slice() else {
        panic!("{rows:?}");
    };
    assert!(failure.contains("nobody waits"), "{failure}");
}

#[test]
fn an_opened_session_refuses_an_actor() {
    let app = Dir::fresh().unwrap();
    for (name, text) in [
        ("app.json", MANIFEST),
        ("app.contract", APP),
        ("app.ts", SCRIPT),
        ("grants.txt", "net.fetch https://api.example.test"),
    ] {
        std::fs::write(app.0.join(name), text).unwrap();
    }
    let session = crate::default_dir(&app.0).unwrap();
    let carriers = crate::AppCarriers::with_builder(crate::built_carrier(), HTTP);
    let started = crate::start_app_verifying(&session, &app.0, Default::default(), carriers, None);
    let why = started.err().expect("the session starts");
    assert!(
        why.contains("dataActor") && why.contains("Run `exact test`"),
        "{why}"
    );
}
