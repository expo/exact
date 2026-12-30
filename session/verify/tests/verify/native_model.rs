//! Walks in which a native model of the test answers the calls of a package.
use super::*;
use exact_engine_api::{CapabilityInfo, Kind, Reply};
use exact_session::test_driver::{NativeAnswers, SuitePlan};
use exact_session::Issued;
use exact_session_verify::{verify_with_native, NativeModel};

pub(super) fn desk_app() -> (tempfile::TempDir, AppBuilder) {
    fn build(_: TypeScriptInput) -> Result<Vec<u8>, String> {
        use exact_js_ibex_compile::{compile_bundle, BundleInput};
        let script = r#"import { fetch } from "exact:http";
let finish;
function quote() {
  __exact_turn_host("local/desk#ask", "{}");
  return new Promise(resolve => { finish = resolve; });
}
function load() {
  try { return fetch("https://api.example.test/item"); } catch { return quote(); }
}
function upload() {
  const init = { method: "PUT", exactBodyFrom: "app:/tmp/a" };
  try { return fetch("https://api.example.test/item", init); } catch { return quote(); }
}
function __exactLocalPump() {
  const reply = __exact_turn_host("poll", "");
  if (!reply) return false;
  if (reply.slice(2, 3) !== "+") throw Error("no desk");
  finish(JSON.parse(reply.slice(3)));
  return true;
}
export { quote, load, upload, __exactLocalPump };"#;
        let range = script.find("export").unwrap()..script.len();
        let names = ["quote", "load", "upload", "__exactLocalPump"];
        let names = names.map(|name| (name.into(), name.into()));
        let bundle = BundleInput::admit(script, range.clone(), &names).unwrap().with_http();
        let module = compile_bundle("app.ts", &bundle, Some(range)).unwrap();
        let grants = ["net.fetch https://api.example.test", "fs.read app:/tmp"].map(String::from);
        Ok(module.with_fetch_grants(&grants).bytes)
    }

    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let write = |path: &str, text: &str| std::fs::write(app.join(path), text).unwrap();
    std::fs::create_dir_all(app.join("modules/desk")).unwrap();
    write("app.json", r#"{"app":{"id":"test.desk","name":"Desk"},"packages":["local/desk"]}"#);
    write("modules/desk/module.contract", "module:\n  async ask() -> string\n");
    let mut script = "import { ask } from \"local/desk\";\n".to_string();
    let (mut mutations, mut sends) = (String::new(), String::new());
    for name in ["quote", "load", "upload"] {
        script += &format!("export const {name} = async (): Promise<string> => await ask();\n");
        mutations += &format!("  mutation {name}d as shape string\n");
        sends += &format!("    send {name}d = {name}()\n");
    }
    write("app.ts", &script);
    let view = "  view:\n    button \"Go\" press=go\n";
    write("app.contract", &format!("component App:\n{mutations}  action go:\n{sends}{view}"));
    let builder = AppBuilder { typescript: build, rust: |_, _| Ok(None), web: |_, _, _| false };
    (dir, builder)
}

/// Calls `quote`, `load` or `upload` of an app whose `app.ts` asks `local/desk`. The last two
/// ask it when their `fetch` fails.
fn desk(native: Option<NativeAnswers>) -> impl Fn(&str) -> Option<Reply> {
    let (dir, builder) = desk_app();
    let app = dir.path();
    let (plan, map) = contract::CompileSession::for_target(None)
        .compile_path_for_verification(&app.join("app.contract"))
        .unwrap();
    let suite = SuitePlan::verification(&plan, map, Some(builder), None);
    let worker = match native {
        Some(native) => suite.module_worker_with_native(app, native),
        None => suite.module_worker(app),
    };
    let worker = worker.unwrap().unwrap();
    move |source| {
        let capability =
            CapabilityInfo { ticket: 1, session: 1, generation: 1, owner: 1, kind: Kind::OneShot };
        let issued = Issued { capability, target: format!("{source}d") };
        worker(issued, source.into(), exact_plan::Value::list(vec![]).to_bytes())
    }
}

/// Answers `call 0`, `call 1` and so on.
fn counting() -> NativeAnswers {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    Box::new(move |request| {
        assert_eq!((&*request.package, &*request.operation), ("local/desk", "ask"));
        let call = calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(exact_plan::Value::str(&format!("call {call}")).to_bytes())
    })
}

fn called(text: &str) -> Option<Reply> {
    Some(Reply::Called(Ok(exact_plan::Value::str(text).to_bytes())))
}

#[test]
fn a_provider_answers_package_calls_from_app_ts() {
    let reply = desk(None)("quote");
    assert!(
        matches!(&reply, Some(Reply::Called(Err(why))) if why.kind == CallFailureKind::Unavailable),
        "{reply:?}"
    );
    let ask = desk(Some(counting()));
    assert_eq!(ask("quote"), called("call 0"));
    assert_eq!(ask("quote"), called("call 1"));
}

#[test]
fn a_function_whose_request_is_withheld_does_not_reach_the_provider() {
    let ask = desk(Some(counting()));
    assert_eq!(ask("load"), None);
    assert_eq!(ask("upload"), None);
    assert_eq!(ask("quote"), called("call 0"));
}

struct Desk(u32);
impl NativeModel for Desk {
    fn call(
        &mut self,
        request: exact_session::test_driver::LocalRequest,
    ) -> Result<Vec<u8>, exact_engine_api::CallFailure> {
        assert_eq!(request.operation, "ask");
        let reply = format!("call {}", self.0);
        self.0 += 1;
        Ok(exact_plan::Value::str(&reply).to_bytes())
    }
    fn state_key(&self) -> Vec<u8> {
        self.0.to_le_bytes().to_vec()
    }
}

#[test]
fn each_authored_case_gets_a_fresh_native_model_and_keeps_its_own_replies() {
    let (dir, builder) = desk_app();
    let app = dir.path();
    std::fs::write(
        app.join("app.contract"),
        LOCAL.replace("use ask from \"local/desk\"\n", "").replace("ask()", "quote()"),
    )
    .unwrap();
    std::fs::write(
        app.join("app.test.contract"),
        r#"test "two replies":
  tap "ask"
  expect text "answer" == "call 0"
  tap "ask"
  expect text "answer" == "call 1"
test "fresh reply":
  tap "ask"
  expect text "answer" == "call 0"
test "explicit answer":
  answer call "ask" with "fixture"
  tap "ask"
  expect text "answer" == "fixture"
test "depleted":
  fail call "ask" as unavailable times 1
  tap "ask"
  tap "ask"
test "replayed mismatch":
  tap "ask"
  expect text "answer" == "call 1"
"#,
    )
    .unwrap();
    let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
    let missing = receipt(app, &opts);
    assert!(missing.to_string().contains("No double for \"ask\""), "{missing}");
    let receipt =
        verify_with_native(app, &opts, exact_session::built_carrier(), || Desk(0)).unwrap();
    let outcome = |name: &str| {
        receipt
            .properties()
            .iter()
            .find(|p| p.to_string().starts_with(name))
            .unwrap_or_else(|| panic!("{receipt}"))
            .outcome()
    };
    assert!(
        matches!(outcome("depleted"), Outcome::Unknown { obligation }
        if obligation.contains("No double for \"ask\"")),
        "{receipt}"
    );
    for fact in [Fact::Requests, Fact::SingleResults] {
        let claim = receipt.claim(fact);
        assert!(claim.to_string().contains("fresh native model"), "{claim}");
    }
    for name in ["two replies", "fresh reply", "explicit answer"] {
        assert!(matches!(outcome(name), Outcome::Held { .. }), "{receipt}");
    }
    assert!(matches!(outcome("replayed mismatch"), Outcome::False { .. }), "{receipt}");
    assert!(receipt.world().iter().any(|line| line.contains("fresh native model")), "{receipt}");
    assert!(!receipt.to_string().contains("asked once of the carrier"), "{receipt}");
    assert!(receipt.to_string().contains("protocol-coverage: not proven"), "{receipt}");
}

#[test]
fn native_walk_replays_a_failure_after_two_identical_replies() {
    struct BusyDesk(u8);
    impl NativeModel for BusyDesk {
        fn call(
            &mut self,
            _: exact_session::test_driver::LocalRequest,
        ) -> Result<Vec<u8>, exact_engine_api::CallFailure> {
            self.0 += 1;
            if self.0 == 3 {
                return Err(exact_engine_api::CallFailure::new(
                    CallFailureKind::Unavailable,
                    "busy",
                ));
            }
            Ok(exact_plan::Value::str("ready").to_bytes())
        }
        fn state_key(&self) -> Vec<u8> {
            vec![self.0]
        }
    }
    let (dir, builder) = desk_app();
    let app = dir.path();
    let source = r#"component App:
  state reported = false
  mutation reply as shape string
  action ask:
    send reply = quote()
  action report:
    reported = true
  always "desk available":
    expect !reported
  view:
    column:
      button "Ask" press=ask
      if failed(reply):
        button "Report" press=report
"#;
    std::fs::write(app.join("app.contract"), source).unwrap();
    let opts = Options { depth: 4, build: Some(builder), ..Options::default() };
    let receipt =
        verify_with_native(app, &opts, exact_session::built_carrier(), || BusyDesk(0)).unwrap();
    assert!(
        receipt.properties().iter().any(|p| p.to_string().contains("desk available")
            && matches!(p.outcome(), Outcome::False { .. })),
        "{receipt}"
    );
}

#[test]
fn native_verification_refuses_data_actor() {
    let (dir, builder) = desk_app();
    let app = dir.path();
    let manifest = r#"{
        "app":{"id":"test.desk","name":"Desk"},
        "packages":["local/desk"],
        "dataActor":{"scope":"session-reset","sources":["quote"]}
    }"#;
    std::fs::write(app.join("app.json"), manifest).unwrap();
    let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
    let Err(Refusal::NoApp(why)) =
        verify_with_native(app, &opts, exact_session::built_carrier(), || Desk(0))
    else {
        panic!("expected a dataActor refusal");
    };
    assert!(why.contains("dataActor") && why.contains("exact test"), "{why}");
}

#[test]
fn native_replay_without_imports_confirms_a_false_property() {
    let (dir, mut builder) = desk_app();
    let app = dir.path();
    builder.typescript = quote;
    std::fs::write(app.join("app.ts"), r#"export function quote(): string { return "A"; }"#)
        .unwrap();
    std::fs::write(
        app.join("app.contract"),
        r#"component App:
  state asked = false
  mutation reply as shape string
  action ask:
    asked = true
    send reply = quote()
  always "never asked":
    expect !asked
  view:
    button "Ask" press=ask
"#,
    )
    .unwrap();
    let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
    let receipt =
        verify_with_native(app, &opts, exact_session::built_carrier(), || Desk(0)).unwrap();
    assert!(
        receipt.properties().iter().any(|p| p.to_string().contains("never asked")
            && matches!(p.outcome(), Outcome::False { .. })),
        "{receipt}"
    );
}

/// A counterexample found beside a waiting native read replays, whether or not the app also calls
/// `app.ts`.
#[test]
fn a_counterexample_beside_a_native_read_replays() {
    let alone = r#"use ask from "local/desk"
component App:
  resource account = ask() as shape string else empty()
  state count = 0
  action wait:
    count = count + 1
  always "never waits":
    expect count == 0
  view:
    column:
      if failed(account):
        text "No account"
      else:
        button "Wait" press=wait
"#;
    let title = "  resource title = quote() as shape string else empty()\n  state count";
    let shown = "    column:\n      if failed(title):\n        text \"No title\"\n      else:\n        text title\n";
    let beside = alone.replace("  state count", title).replace("    column:\n", shown);
    let (dir, mut builder) = desk_app();
    builder.typescript = quote;
    let app = dir.path();
    let write = |path: &str, text: &str| std::fs::write(app.join(path), text).unwrap();
    write("app.ts", "export function quote(): string { return \"A\"; }");
    write("modules/desk/module.contract", "module:\n  read ask() -> string\n");
    let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
    let check = |r: Receipt| {
        assert!(r.to_string().contains("left the calls to ask waiting"), "{r}");
        let property = r.properties().iter().find(|p| p.to_string().starts_with("never waits"));
        assert!(matches!(property.unwrap().outcome(), Outcome::False { .. }), "{r}");
    };
    write("app.contract", alone);
    check(receipt(app, &opts));
    write("app.contract", &beside);
    check(receipt(app, &opts));
    check(verify_with_native(app, &opts, exact_session::built_carrier(), || Desk(0)).unwrap());
}

#[test]
fn native_failure_witness_requires_matching_model_state() {
    // Successful delivery erases the difference. Injecting a failure skips the model call.
    struct Initial(usize);
    impl NativeModel for Initial {
        fn call(
            &mut self,
            _: exact_session::test_driver::LocalRequest,
        ) -> Result<Vec<u8>, exact_engine_api::CallFailure> {
            self.0 = 0;
            Ok(exact_plan::Value::str("ready").to_bytes())
        }
        fn state_key(&self) -> Vec<u8> {
            self.0.to_le_bytes().to_vec()
        }
    }
    let (dir, builder) = desk_app();
    let app = dir.path();
    let source = LOCAL
        .replace("use ask from \"local/desk\"\n", "")
        .replace("ask()", "quote()")
        .replace("if failed(reply)", "if asked > 9:\n        if failed(reply)")
        .replace("        text \"Failed\"", "          text \"Failed\"");
    std::fs::write(app.join("app.contract"), source).unwrap();
    let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
    let run = |diverge| {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let next = AtomicUsize::new(1);
        verify_with_native(app, &opts, exact_session::built_carrier(), move || {
            Initial(next.fetch_add(usize::from(diverge), Ordering::Relaxed))
        })
        .unwrap()
    };
    let matched = run(false);
    assert_eq!(said(&matched, Fact::Requests).0, "false", "{matched}");
    let different = run(true);
    assert!(
        matches!(different.claim(Fact::Requests).outcome(), Outcome::Unknown { obligation } if obligation.contains("does not replay")),
        "{different}"
    );
}

#[test]
fn a_direct_send_can_share_the_walk_model_with_a_script_call() {
    let (dir, builder) = desk_app();
    let app = dir.path();
    std::fs::write(
        app.join("modules/desk/module.contract"),
        "module:\n  async ask() -> string\n  present confirm(id: string) -> bool\n",
    )
    .unwrap();
    std::fs::write(
        app.join("app.contract"),
        r#"use confirm as prompt from "local/desk"
component App:
  mutation allowed as shape bool then resume
  mutation reply as shape string
  action resume:
    send reply = quote()
  action press:
    send allowed = prompt(id="one")
  view:
    button "Ask" press=press
"#,
    )
    .unwrap();
    let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
    let waiting =
        verify_with_native(app, &opts, exact_session::built_carrier(), || Desk(0)).unwrap();
    assert!(waiting.to_string().contains("left the calls to confirm waiting"), "{waiting}");
    use exact_engine_api::CallFailure;
    use exact_plan::Value;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    struct Confirm {
        desk: Desk,
        seen: Arc<AtomicBool>,
    }
    impl NativeModel for Confirm {
        fn direct_send(
            &mut self,
            package: &str,
            operation: &str,
            args: &[u8],
        ) -> Option<Result<Vec<u8>, CallFailure>> {
            assert_eq!((package, operation), ("local/desk", "confirm"));
            assert_eq!(args, Value::list(vec![Value::record(vec![Value::str("one")])]).to_bytes());
            self.desk.0 += 1;
            Some(Ok(Value::Bool(true).to_bytes()))
        }

        fn call(
            &mut self,
            request: exact_session::test_driver::LocalRequest,
        ) -> Result<Vec<u8>, CallFailure> {
            if self.desk.0 == 1 {
                self.seen.store(true, Ordering::Relaxed);
            }
            self.desk.call(request)
        }
        fn state_key(&self) -> Vec<u8> {
            self.desk.state_key()
        }
    }
    let answered = Arc::new(AtomicBool::new(false));
    let seen = answered.clone();
    let result = verify_with_native(app, &opts, exact_session::built_carrier(), move || Confirm {
        desk: Desk(0),
        seen: seen.clone(),
    })
    .unwrap();
    assert!(answered.load(Ordering::Relaxed), "{result}");
    assert!(!result.to_string().contains("native-calls: not proven"), "{result}");
    assert!(result.to_string().contains("protocol-coverage: not proven"));
}

/// A direct reply that a property forbids has a counterexample that a session replays, whether or
/// not `app.ts` imports an operation of a package.
#[test]
fn a_counterexample_after_a_direct_send_replays() {
    struct Yes(u8);
    impl NativeModel for Yes {
        fn call(
            &mut self,
            _: exact_session::test_driver::LocalRequest,
        ) -> Result<Vec<u8>, exact_engine_api::CallFailure> {
            Ok(exact_plan::Value::str("asked").to_bytes())
        }
        fn direct_send(
            &mut self,
            _: &str,
            _: &str,
            _: &[u8],
        ) -> Option<Result<Vec<u8>, exact_engine_api::CallFailure>> {
            self.0 += 1;
            Some(Ok(exact_plan::Value::Bool(true).to_bytes()))
        }
        fn state_key(&self) -> Vec<u8> {
            vec![self.0]
        }
    }
    let (dir, imports) = desk_app();
    let app = dir.path();
    let write = |path: &str, text: &str| std::fs::write(app.join(path), text).unwrap();
    write(
        "modules/desk/module.contract",
        "module:\n  async ask() -> string\n  present confirm(id: string) -> bool\n",
    );
    write(
        "app.contract",
        r#"use confirm from "local/desk"
component App:
  state agreed = false
  mutation allowed as shape bool then resume
  mutation reply as shape string
  action resume:
    agreed = true
    send reply = quote()
  action press:
    send allowed = confirm(id="one")
  always "never agreed":
    expect !agreed
  view:
    button "Ask" press=press
"#,
    );
    let check = |builder| {
        let opts = Options { depth: 1, build: Some(builder), ..Options::default() };
        let r = verify_with_native(app, &opts, exact_session::built_carrier(), || Yes(0)).unwrap();
        let property = r.properties().iter().find(|p| p.to_string().starts_with("never agreed"));
        assert!(matches!(property.unwrap().outcome(), Outcome::False { .. }), "{r}");
        assert!(!r.to_string().contains("native-calls: not proven"), "{r}");
    };
    check(imports);
    write("app.ts", "export function quote(): string { return \"A\"; }");
    check(AppBuilder { typescript: quote, ..imports });
}
