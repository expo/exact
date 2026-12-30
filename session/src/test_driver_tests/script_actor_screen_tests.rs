//! Iterators of the session actor for resources that belong to a screen or to an item of a list.
use super::script_actor_tests::with_globals;
use super::script_http_tests::reported_of;

const SOURCE: &str = r#"
let starts = 0;
const closed = [];
function notes(room) {
  const id = room + ++starts;
  let reads = 0;
  return {
    async next() {
      const n = ++reads;
      if (n > 1 || room === "late") await new Promise(resolve => setTimeout(resolve, 10));
      if (room === "short" && n > 2) return { done: true };
      if (room === "bad" && n > 1) throw Error("read failed");
      return { value: id + "/" + n, done: false };
    },
    async return() { closed.push(id); return { done: true }; }
  };
}
// Iterators that end together end in any order.
function ended() { return closed.sort().join(","); }
export { notes, ended };
"#;

fn passes(app: &str, tests: &str) {
    let rows = reported_of(&[
        (
            "app.json",
            r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"dataActor":{"scope":"session-reset","sources":["notes","ended"]}}"#,
        ),
        ("app.contract", app),
        ("app.ts", &with_globals(SOURCE)),
        ("grants.txt", "net.fetch https://api.example.test"),
        ("app.test.contract", tests),
    ]);
    assert_eq!(rows.len(), tests.matches("test \"").count(), "{rows:?}");
    assert!(rows.iter().all(|row| row.2.is_empty()), "{rows:?}");
}

#[test]
fn each_open_screen_follows_its_own_iterator() {
    passes(
        r#"routes nav:
  home "/" Home
  chat "/chat/:room" Chat
  notfound Home

component App:
  mutation gone as shape string
  action open(room: string):
    nav = push(nav, path("chat", room))
  action leave:
    nav = back(nav)
  action check:
    send gone = ended()
  action again:
    nav = reset(nav, path("chat", "c"))
  view:
    column:
      button("A", press=open("a"), testId="a")
      button("B", press=open("b"), testId="b")
      button("Back", press=leave, testId="back")
      button("Check", press=check, testId="check")
      button("Reset", press=again, testId="reset")
      outlet
component Home:
  view:
    text "Home"
component Chat:
  props:
    room: string
  resource feed = notes(room) as shape string else empty()
  view:
    text `${feed} ${pending(feed)} ${current(feed)}` testId="feed"
"#,
        r#"test "two screens of one route":
  tap "a"
  expect text "feed" == "a1/1 false true"
  clock +10
  expect text "feed" == "a1/2 false true"
  tap "b"
  expect text "feed" == "b2/1 false true"
  clock +10
  expect text "feed" == "b2/2 false true"
  tap "back"
  expect text "feed" == "a1/3 false true"
  tap "check"
  expect state gone == "b2"
  clock +10
  expect text "feed" == "a1/4 false true"
  tap "back"
  tap "check"
  expect state gone == "a1,b2"
  clock +50
  tap "check"
  expect state gone == "a1,b2"
  expect no failures
test "a reset opens the screen on a new client":
  tap "a"
  tap "b"
  clock +10
  expect text "feed" == "b2/2 false true"
  tap "reset"
  expect text "feed" == "c1/1 false true"
  clock +10
  expect text "feed" == "c1/2 false true"
  tap "check"
  expect state gone == ""
  expect no failures
"#,
    );
}

#[test]
fn each_item_of_a_list_follows_its_own_iterator() {
    passes(
        r#"routes nav:
  home "/"
component App:
  state rooms = ["a", "short"]
  mutation gone as shape string
  resource feeds = notes(room) for room in rooms key=room as shape string
  action change(next: string):
    rooms = next.split(",")
  action reload:
    refresh feeds
  action hide:
    rooms = []
  action again:
    nav = reset(nav, path("home"))
  action close:
    rooms = []
    nav = reset(nav, path("home"))
  action check:
    send gone = ended()
  view:
    column:
      text `${feeds.join(" ")} ${pending(feeds)} ${failed(feeds)} ${current(feeds)}` testId="feeds"
      button("Swap", press=change("b,a"), testId="swap")
      button("Bad", press=change("a,bad"), testId="bad")
      button("Late", press=change("late,a"), testId="late")
      button("Reload", press=reload, testId="reload")
      button("Hide", press=hide, testId="hide")
      button("Reset", press=again, testId="reset")
      button("Close", press=close, testId="close")
      button("Check", press=check, testId="check")
"#,
        r#"test "a changed list keeps the iterators of its items":
  expect text "feeds" == "a1/1 short2/1 false false true"
  clock +20
  expect text "feeds" == "a1/3 short2/2 false false true"
  tap "swap"
  expect text "feeds" == "b3/1 a1/3 false false true"
  clock +10
  expect text "feeds" == "b3/2 a1/4 false false true"
  tap "hide"
  tap "check"
  expect state gone == "a1,b3"
test "a failed read ends one iterator":
  tap "bad"
  expect text "feeds" == "a1/1 bad3/1 false false true"
  clock +10
  expect text "feeds" == "a1/2 bad3/1 false true false"
  clock +10
  expect text "feeds" == "a1/3 bad3/1 false true false"
  tap "check"
  expect state gone == "bad3,short2"
test "a refresh starts every iterator again":
  tap "reload"
  expect text "feeds" == "a3/1 short4/1 false false true"
  tap "check"
  expect state gone == "a1,short2"
test "a reset clears every item and asks again":
  tap "late"
  expect text "feeds" == " a1/1 true false false"
  clock +10
  expect text "feeds" == "late3/1 a1/2 false false true"
  tap "reset"
  expect text "feeds" == " a2/1 true false false"
  clock +10
  expect text "feeds" == "late1/1 a2/2 false false true"
test "a reset that empties the list ends every iterator":
  clock +10
  tap "close"
  expect text "feeds" == " false false true"
  clock +10
  expect text "feeds" == " false false true"
"#,
    );
}
