//! The account in a test of an app with sign-in, and what a window with a collection keeps.
use super::*;

const MANIFEST: &str = r#"{
  "app": { "id": "com.example.reader", "name": "Reader" },
  "auth": {
    "kind": "oauth2-pkce",
    "issuer": "https://id.example",
    "clientId": "reader",
    "authorizationEndpoint": "https://id.example/authorize",
    "tokenEndpoint": "https://id.example/token",
    "userInfoEndpoint": "https://id.example/me",
    "resource": "https://example.org/books",
    "scopes": ["openid"],
    "callback": "com.example.reader:/oauth",
    "secret": "auth.access_token"
  }
}"#;

fn run(manifest: &str, source: &str, tests: &str) -> exact_op::Outcome {
    let dir = Dir::fresh().unwrap();
    std::fs::write(dir.0.join("app.json"), manifest).unwrap();
    std::fs::write(dir.0.join("app.contract"), source).unwrap();
    std::fs::write(dir.0.join("app.test.contract"), tests).unwrap();
    exact_test(&dir.0, "app.test.contract")
}

/// An app that declares `account` and `outcome` as the fields it reads.
fn reader(account: &str, outcome: &str) -> String {
    format!(
        r#"type Account = {{ {account} }}
type Outcome = {{ {outcome} }}
component App:
  resource account = exactAccount() as shape Account
  mutation entered as shape Outcome
  mutation left as shape Outcome
  state tab = "" restore
  action signIn:
    send entered = exactSignIn()
  action signOut:
    send left = exactSignOut()
  action pick:
    tab = "A"
  view:
    column:
      text account.state testId="state"
      button "Sign in" press=signIn testId="sign-in"
      button "Sign out" press=signOut testId="sign-out"
      button "Pick" press=pick testId="pick"
"#
    )
}

#[test]
fn the_account_follows_a_sign_in_and_a_sign_out() {
    let tests = r#"test "cancelled":
  expect text "state" == "signed-out"
  tap "sign-in"
  expect text "state" == "signed-out"
test "signed in and out":
  answer call "exactSignIn" with SIGNED_IN
  tap "sign-in"
  expect text "state" == "signed-in"
  tap "pick"
  reload
  expect text "state" == "signed-in"
  expect state tab == "A"
  tap "sign-out"
  expect text "state" == "signed-out"
  expect state tab == ""
  expect stored secret "auth.access_token" none
  reload
  expect text "state" == "signed-out"
test "a held reply":
  stored secret "auth.access_token" "abc"
  defer send left
  tap "sign-out"
  expect text "state" == "signed-in"
  release send left
  expect text "state" == "signed-out"
"#;
    for (account, outcome, signed_in) in [
        (
            "state: string, subject: string, error: string",
            "ok: bool, code: string, message: string, retryable: bool",
            r#"{ "ok": true, "code": "signed_in", "message": "", "retryable": false }"#,
        ),
        ("state: string", "ok: bool", r#"{ "ok": true }"#),
        (
            "state: string, error: string",
            "code: string",
            r#"{ "code": "signed_in" }"#,
        ),
    ] {
        let tests = tests.replace("SIGNED_IN", signed_in);
        let out = run(MANIFEST, &reader(account, outcome), &tests);
        assert_eq!(
            out.text, "3 tests, 0 failed",
            "{account}: {:?}",
            out.findings
        );
    }
}

/// The account changes when the reply lands, not when the test gives it.
#[test]
fn a_held_reply_leaves_the_account_until_it_lands() {
    let tests = r#"test "sign-out held, then reload":
  stored secret "auth.access_token" "abc"
  defer send left
  tap "sign-out"
  reload
  expect text "state" == "signed-in"
test "sign-in held, then reload":
  answer call "exactSignIn" with { "ok": true }
  defer send entered
  tap "sign-in"
  expect stored secret "auth.access_token" none
  reload
  expect text "state" == "signed-out"
test "sign-in call held":
  answer call "exactSignIn" with { "ok": true }
  defer call "exactSignIn"
  tap "sign-in"
  expect stored secret "auth.access_token" none
  release call "exactSignIn"
  expect text "state" == "signed-in"
test "sign-out released":
  stored secret "auth.access_token" "abc"
  defer send left
  tap "sign-out"
  release send left
  expect stored secret "auth.access_token" none
"#;
    let out = run(MANIFEST, &reader("state: string", "ok: bool"), tests);
    assert_eq!(out.text, "4 tests, 0 failed", "{:?}", out.findings);
}

/// A test's own answers win, also over a sign-out that fails.
#[test]
fn authored_account_answers_are_asked_again_after_a_change() {
    let answer =
        |state: &str| format!("  answer call \"exactAccount\" with {{ \"state\": \"{state}\" }}\n");
    let (signed_in, signed_out) = (answer("signed-in"), answer("signed-out"));
    let tests = format!(
        r#"test "authored":
{signed_in}  expect text "state" == "signed-in"
{signed_out}  expect text "state" == "signed-in"
  tap "sign-out"
  expect text "state" == "signed-out"
test "refused":
  stored secret "auth.access_token" "abc"
  answer call "exactSignOut" with {{ "ok": false }}
  tap "sign-out"
  expect text "state" == "signed-in"
  reload
  expect text "state" == "signed-in"
"#
    );
    let out = run(MANIFEST, &reader("state: string", "ok: bool"), &tests);
    assert_eq!(out.text, "2 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn a_collection_app_keeps_its_states_through_a_reload() {
    let source = r#"type Note = { id: string }
collection notes: Note key id origin:
  order (id)
component App:
  state draft = "" persist
  state tab = "" restore
  state initial = draft
  action edit(value: string):
    draft = value
  action pick:
    tab = "A"
  view:
    column:
      input value=draft input=edit aria-label="Draft" testId="draft"
      button "Pick" press=pick testId="pick"
      list virtualized=true height=200 estimated-item-height=40:
        for note in notes:
          text note.id
"#;
    let tests = r#"test "kept":
  type "draft" "tea"
  tap "pick"
  reload
  expect state initial == "tea"
  expect state tab == "A"
test "stored":
  stored draft "old"
  stored tab "B"
  expect state initial == "old"
  expect state tab == "B"
test "a new case":
  expect state draft == ""
  expect state tab == ""
"#;
    let manifest = r#"{"app":{"id":"dev.exact.kept","name":"Kept"}}"#;
    let out = run(manifest, source, tests);
    assert_eq!(out.text, "3 tests, 0 failed", "{:?}", out.findings);
}

/// A replay of the session asks for the account again where the session did.
#[test]
fn a_reopened_checkpoint_replays_the_account_after_a_sign_out() {
    let dir = Dir::fresh().unwrap();
    std::fs::write(dir.0.join("app.json"), MANIFEST).unwrap();
    std::fs::write(
        dir.0.join("app.contract"),
        reader("state: string", "ok: bool"),
    )
    .unwrap();
    let mode = CompileMode::Authored;
    let steps = r#"test "out":
  stored secret "auth.access_token" "abc"
  tap "sign-out"
  tap "pick"
"#;
    let tests = parse(&dir.0, steps, mode).unwrap();
    super::run(
        &dir.0,
        crate::built_carrier(),
        &tests[0],
        mode,
        |client, result| {
            assert!(result.failures.is_empty(), "{result:?}");
            let state = |client: &Client| match call(client, Op::TestValue("account.state".into()))
            {
                Ok(Answer::TestValue(Ok(crate::api::TestValue::Text(state)))) => state,
                other => panic!("no text for `account.state`: {other:?}"),
            };
            assert_eq!(state(client), "signed-out");
            let checkpoint = client.checkpoint();
            assert!(matches!(
                call(client, Op::Reopen(checkpoint))?,
                Answer::Url(_)
            ));
            assert_eq!(state(client), "signed-out");
            Ok(())
        },
    )
    .unwrap();
}

/// Without a reload the account changes, and the rows of the one test identity stay.
#[test]
fn an_account_collection_follows_a_sign_out() {
    let source = r#"type Note = { id: string }
type Account = { state: string }
type Outcome = { ok: bool }
collection notes: Note key id origin:
  order (id)
  partition account keep-sealed
component App:
  resource account = exactAccount() as shape Account
  mutation left as shape Outcome
  state tab = "" restore
  action signOut:
    send left = exactSignOut()
  action pick:
    tab = "A"
  view:
    column:
      text account.state testId="state"
      button "Sign out" press=signOut testId="sign-out"
      button "Pick" press=pick testId="pick"
      list virtualized=true height=200 estimated-item-height=40:
        for note in notes:
          text note.id
"#;
    let tests = r#"test "signed out":
  stored secret "auth.access_token" "abc"
  tap "pick"
  reload
  expect text "state" == "signed-in"
  expect state tab == "A"
  tap "sign-out"
  expect text "state" == "signed-out"
  expect state tab == ""
"#;
    let out = run(MANIFEST, source, tests);
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}

/// The example of the guide, on the app that it names.
#[test]
fn the_guide_signs_in_to_notes_and_out() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let guide = std::fs::read_to_string(root.join("docs/site/pages/testing.md")).unwrap();
    let blocks = guide.split("```contract-test\n").skip(1);
    let mut blocks = blocks.map(|block| block.split("```").next().unwrap());
    let example = blocks.find(|block| block.starts_with("test \"Sign in and out\""));
    let notes = root.join("apps/notes/release");
    let read = |name| std::fs::read_to_string(notes.join(name)).unwrap();
    let out = run(&read("app.json"), &read("app.contract"), example.unwrap());
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn two_types_for_the_account_are_refused_with_the_remedy() {
    let source = r#"type Account = { state: string }
type Who = { subject: string }
component App:
  resource account = exactAccount() as shape Account
  resource who = exactAccount() as shape Who
  view:
    text account.state testId="state"
"#;
    let out = run(
        MANIFEST,
        source,
        "test \"opens\":\n  expect tree has \"state\"\n",
    );
    let told = &out.findings[0].message;
    let remedy = "For `exactAccount()`, declare one type with all the fields that the app reads.";
    assert!(told.contains(remedy), "{told}");
}
