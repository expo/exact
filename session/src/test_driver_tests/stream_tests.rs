use super::*;

fn run(app: &Path, script: &str, expected: &str) {
    std::fs::write(app.join("app.test.contract"), script).unwrap();
    let out = exact_test(app, "app.test.contract");
    assert_eq!(out.text, expected, "{:?}", out.findings);
}

#[test]
fn chat_events_follow_the_subscription_clock_and_retire_with_the_reader() {
    let dir = Dir::fresh().unwrap();
    let app = &dir.0;
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.chat","name":"Chat"},
        "event_streams":{"message":{"on_open":"opened","on_event":"received","on_end":"ended"}}}"#,
    )
    .unwrap();
    std::fs::write(
        app.join("app.contract"),
        r#"type Message = { text: string }
source chat() -> Message:
  url "https://chat.example/messages"
routes nav:
  tab chat "/":
    away "/away"
component Chat:
  state visible = true
  state history = ""
  state opens = 0
  state ends = 0
  state outcome = ""
  state atDeadline = ""
  state label = ""
  resource message = chat() when visible && top(nav).name == "chat" as shape Message else empty()
  derive formatted = "[" + message.text + "]"
  task later mount:
    after(100, snapshot)
  action snapshot:
    atDeadline = history
  action opened:
    opens = opens + 1
  action received:
    history = history + message.text
    label = formatted
    visible = message.text != "stop"
  action ended:
    ends = ends + 1
    outcome = failed(message) ? "failed" : "closed"
  action leave:
    nav = push(nav, "/away")
  action reconnect:
    refresh message
  view:
    column:
      text history testId="history"
      text message.text testId="latest"
      text (failed(message) ? "failed" : pending(message) ? "waiting" : "ready") testId="status"
      button "Leave" press=leave testId="leave"
      button "Reconnect" press=reconnect testId="reconnect"
"#,
    )
    .unwrap();
    run(
        app,
        r#"answer events "message" with [at 99 {"text":"Hi"}, at 100 {"text":"!"}] close at 101
test "Two chat messages":
  expect state opens == 1
  expect fetch "https://chat.example/messages" has header "Accept"
  expect text "status" == "waiting"
  clock +98
  expect text "history" == ""
  clock +1
  expect text "history" == "Hi"
  expect text "status" == "ready"
  clock +1
  expect text "history" == "Hi!"
  expect state ends == 0
  clock +10000
  expect state ends == 1
  expect state outcome == "closed"
  expect text "latest" == "!"
  expect fetch "https://chat.example/messages" times == 1
  expect no failures
test "A single advance visits each deadline, timers first":
  clock +200
  expect state atDeadline == "Hi"
  expect state label == "[!]"
  expect text "history" == "Hi!"
test "Reload drops the old reader":
  clock +99
  reload
  clock +98
  expect text "history" == ""
  clock +1
  expect text "history" == "Hi"
  expect state ends == 0
  expect fetch "https://chat.example/messages" times == 2
test "Leaving chat retires the reader":
  clock +99
  tap "leave"
  clock +200
  expect state ends == 0
  expect text "history" == "Hi"
  back
  clock +98
  expect text "history" == "Hi"
  clock +3
  expect text "history" == "HiHi!"
  expect state ends == 1
  expect fetch "https://chat.example/messages" times == 2
test "Before data":
  before data
  answer events "message" with [at 0 {"text":"Hello"}]
  expect state opens == 0
  clock data
  expect state opens == 1
  expect text "history" == "Hello"
test "A replacement rule affects only the next subscription":
  clock +99
  answer events "message" with [at 1 {"text":"B"}]
  clock +1
  expect text "history" == "Hi!"
  tap "reconnect"
  clock settle
  expect text "history" == "Hi!B"
  expect state ends == 0
  expect fetch "https://chat.example/messages" times == 2
test "Reject the second value and ignore the rest":
  answer events "message" with [at 0 {"text":"A"}, at 1 {"text":false}, at 1 {"text":"B"}]
  clock +1
  expect text "history" == "A"
  expect text "latest" == "A"
  expect text "status" == "failed"
  expect state outcome == "failed"
  expect state ends == 1
test "An explicit refresh retries a failed subscription":
  answer events "message" with [] error at 10
  clock +100
  expect state opens == 1
  expect state outcome == "failed"
  answer events "message" with [at 2 {"text":"stop"}, at 2 {"text":"late"}] close at 2
  tap "reconnect"
  clock +2
  expect state opens == 2
  expect text "history" == "stop"
  expect state ends == 1
  expect no failures
"#,
        "8 tests, 0 failed",
    );
    std::fs::write(
        app.join("app.test.contract"),
        r#"test "Unknown resource":
  answer events "typo" with []
  clock +1
"#,
    )
    .unwrap();
    let out = exact_test(app, "app.test.contract");
    assert!(
        out.findings
            .iter()
            .any(|d| d.message.contains("No stream resource named \"typo\"")),
        "{:?}",
        out.findings
    );
}

#[test]
fn a_local_module_stream_uses_the_same_schedule_and_its_own_type() {
    let dir = Dir::fresh().unwrap();
    let app = &dir.0;
    std::fs::create_dir_all(app.join("modules/meter/apple")).unwrap();
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"test.meter","name":"Meter"},"packages":["local/meter"]}"#,
    )
    .unwrap();
    std::fs::write(
        app.join("modules/meter/apple/Meter.swift"),
        "struct Meter {}",
    )
    .unwrap();
    std::fs::write(
        app.join("modules/meter/module.contract"),
        "module:\n  stream samples(sensor: string): number latest-value\n",
    )
    .unwrap();
    std::fs::write(
        app.join("app.contract"),
        r#"use samples from "local/meter"
component Meter:
  state sensor = "left"
  resource reading = samples(sensor=sensor) as shape number else empty()
  action change:
    sensor = "right"
  action retry:
    refresh reading
  view:
    column:
      text reading testId="value"
      text (failed(reading) ? "failed" : current(reading) ? "current" : "waiting") testId="status"
      button "Retry" testId="retry" press=retry
      button "Change" testId="change" press=change
"#,
    )
    .unwrap();
    run(
        app,
        r#"test "A disconnected meter keeps its last reading":
  answer events "reading" with [at 0 42] error at 10
  expect text "value" == "42"
  expect text "status" == "current"
  clock +10
  expect text "value" == "42"
  expect text "status" == "failed"
  expect sent samples times == 1
  answer events "reading" with [at 1 43, at 2 false]
  tap "retry"
  expect sent samples times == 2
  clock +1
  expect text "status" == "current"
  clock +1
  expect text "value" == "43"
  expect text "status" == "failed"
test "Changing sensors retires pending samples and errors":
  answer events "reading" with [at 99 10, at 100 20] error at 101
  clock +99
  tap "change"
  expect sent samples times == 2
  clock +98
  expect text "status" == "waiting"
  clock +1
  expect text "value" == "10"
  clock +1
  expect text "value" == "20"
  clock +1
  expect text "status" == "failed"
"#,
        "2 tests, 0 failed",
    );
}
