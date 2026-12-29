use super::*;

/// Each test starts at epoch 1000, so `at=6000` is five seconds later.
const APP: &str = r#"use scheduleLocal, cancelLocal, notificationshow, NotificationEvent from "{scope}/notifications"
component App:
  state heard = "none"
  state count = 0
  action remind:
    scheduleLocal(id="r", title="Read", body="Chapter 3", at=6000)
  action again:
    scheduleLocal(id="r", title="Again", at=9000)
  action soon:
    scheduleLocal(id="now", title="Now")
  action daily:
    scheduleLocal(id="r", title="Daily", daily="08:30")
  action drop:
    cancelLocal(id="r")
  action arrived(e: NotificationEvent):
    heard = `${e.id}, ${e.title}, ${e.body}${e.action}${e.reply}${e.data}`
    count = count + 1
  view:
    column notificationshow=arrived:
      text heard testId="heard"
      text `${count}` testId="count"
      button "Remind" press=remind testId="remind"
      button "Again" press=again testId="again"
      button "Now" press=soon testId="soon"
      button "Daily" press=daily testId="daily"
      button "Drop" press=drop testId="drop"
"#;

fn scoped(text: &str) -> String {
    text.replace("{scope}", "@exact")
}

/// The app, and its tests with the permission granted.
fn written(script: &str) -> (Dir, String) {
    let dir = Dir::fresh().unwrap();
    let app = &dir.0;
    let manifest = r#"{"app":{"id":"dev.exact.shows","name":"Shows"},
        "packages":["{scope}/notifications"],"grants":["notifications.deliver"]}"#;
    std::fs::write(app.join("app.json"), scoped(manifest)).unwrap();
    std::fs::write(app.join("app.contract"), scoped(APP)).unwrap();
    let script = format!("prefer permission.notifications granted\n{script}");
    std::fs::write(app.join("app.test.contract"), &script).unwrap();
    (dir, script)
}

fn passes(script: &str) {
    let (dir, _) = written(script);
    let out = exact_test(&dir.0, "app.test.contract");
    assert!(out.text.contains(", 0 failed"), "{:?}", out.findings);
}

#[test]
fn a_visible_page_hears_a_reminder_when_the_clock_reaches_it() {
    passes(
        r#"test "reached":
  epoch 1000
  tap "remind"
  clock +4999
  expect text "heard" == "none"
  clock +1
  expect text "heard" == "r, Read, Chapter 3{}"
test "passed":
  epoch 1000
  tap "remind"
  clock +60000
  expect text "heard" == "r, Read, Chapter 3{}"
  expect text "count" == "1"
test "without a time":
  epoch 1000
  tap "soon"
  expect text "heard" == "now, Now, {}"
"#,
    );
}

#[test]
fn a_hidden_page_hears_no_reminder() {
    passes(
        r#"test "hidden":
  epoch 1000
  tap "remind"
  prefer visibility-state hidden
  clock +5000
  expect text "heard" == "none"
  prefer visibility-state visible
  clock +5000
  expect text "heard" == "none"
"#,
    );
}

#[test]
fn a_page_hears_only_the_reminders_that_were_shown() {
    passes(
        r#"test "replaced":
  epoch 1000
  tap "remind"
  tap "again"
  clock +5000
  expect text "heard" == "none"
  clock +3000
  expect text "heard" == "r, Again, {}"
  expect text "count" == "1"
test "cancelled":
  epoch 1000
  tap "remind"
  answer call "cancelLocal" with null
  tap "drop"
  clock +5000
  expect text "heard" == "none"
test "daily":
  epoch 1000
  tap "remind"
  tap "daily"
  clock +5000
  expect text "heard" == "none"
test "denied":
  epoch 1000
  prefer permission.notifications denied
  tap "remind"
  clock +5000
  expect text "heard" == "none"
"#,
    );
}

#[test]
fn a_replayed_session_hears_the_reminder_again() {
    let (dir, script) = written(
        r#"test "reached":
  epoch 1000
  tap "remind"
  clock +5000
  expect text "heard" == "r, Read, Chapter 3{}"
"#,
    );
    let mode = CompileMode::Authored;
    let tests = parse(&dir.0, &script, mode).unwrap();
    let carrier = crate::built_carrier();
    crate::test_driver::run(&dir.0, carrier, &tests[0], mode, |client, result| {
        assert!(result.failures.is_empty(), "{result:?}");
        let last = |client: &Client| match call(client, Op::Record(Range::Since(None))) {
            Ok(Answer::Record(mut entries)) => entries.pop().expect("a turn"),
            _ => panic!("no journal"),
        };
        let (before, checkpoint) = (last(client), client.checkpoint());
        assert!(before.input.to_string().contains("notificationshow"));
        call(client, Op::Reopen(checkpoint.clone()))?;
        assert_eq!(client.checkpoint(), checkpoint);
        let after = last(client);
        assert_eq!(before.input.to_string(), after.input.to_string());
        assert_eq!(before.commit, after.commit);
        Ok(())
    })
    .unwrap();
}

#[test]
fn reopening_before_a_reminder_restores_its_deadline() {
    let (dir, script) = written(
        r#"test "waiting":
  epoch 1000
  tap "remind"
"#,
    );
    let mode = CompileMode::Authored;
    let mut tests = parse(&dir.0, &script, mode).unwrap();
    let post = tests[0].steps.pop().unwrap();
    crate::test_driver::run(
        &dir.0,
        crate::built_carrier(),
        &tests[0],
        mode,
        |client, result| {
            assert!(result.failures.is_empty(), "{result:?}");
            let shows = || -> Result<usize, String> {
                advance(client, TestClock::Advance(5000.))?;
                settle(client)?;
                let Answer::Record(entries) = call(client, Op::Record(Range::Since(None)))? else {
                    panic!("no journal");
                };
                Ok(entries
                    .iter()
                    .filter(|entry| entry.input.to_string().contains("notificationshow"))
                    .count())
            };
            let empty = client.checkpoint();
            run_step(client, &post)?;
            let waiting = client.checkpoint();
            assert_eq!(shows()?, 1);
            call(client, Op::Reopen(waiting.clone()))?;
            assert_eq!(shows()?, 1);
            call(client, Op::Reopen(waiting))?;
            call(client, Op::Reopen(empty))?;
            assert_eq!(shows()?, 0);
            Ok(())
        },
    )
    .unwrap();
}
