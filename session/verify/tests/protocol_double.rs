//! A native package needs fixture evidence for each call and passive view in the plan
//! (LLP 1196 D4). No system clipboard is used.
use exact_engine_api::{CallFailure, CallFailureKind};
use exact_module_door::lease::HostCoordinatorRegistry;
use exact_module_door::{Binding, CallOrigin, ModuleDoor, PermissionState, SessionGrants};
use exact_module_doubles::{
    qualify_double, L1Reducer, L1SessionHost, ProtocolCoverage, QualifiedDouble, RecordedCall,
    ReducerEffect, ReducerInput, ReducerState, StepEnv,
};
use exact_module_schema::Target;
use exact_pkg_clipboard::{schema, ClipboardReducer, PACKAGE_ID, WRITE_URL};
use exact_plan::Value;
use exact_session::cli::{AppBuilder, TypeScriptInput};
use exact_session::test_driver::LocalRequest;
use exact_session_verify::api::{Fact, Outcome, Receipt};
use exact_session_verify::{verify_with_native, NativeModel, Options};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

const APP: &str = r#"component App:
  state said = ""
  mutation copied as shape string then done
  action done:
    said = "Copied"
  action link:
    send copied = copy("https://exact.example/a")
  action note:
    send copied = copy("no address")
  view:
    column:
      button "Copy link" press=link
      button "Copy note" press=note
      if failed(copied):
        text "Not copied" testId="refused"
      text said testId="copied"
"#;

const TESTS: &str = r#"test "a link is copied":
  tap "Copy link"
  expect text "copied" == "Copied"
test "a note is refused":
  tap "Copy note"
  expect text "refused" == "Not copied"
"#;

fn door(binding: Binding) -> ModuleDoor {
    let mut grants = SessionGrants::default();
    grants.capabilities.insert("clipboard.read".into());
    grants.capabilities.insert("clipboard.write".into());
    let mut door = ModuleDoor::new(1, 1, Target::Ios, vec![schema()], grants, false).unwrap();
    let slices = BTreeSet::from(["core".into(), "link".into()]);
    door.bind_package(PACKAGE_ID, "default", binding, slices, true, PermissionState::Granted)
        .unwrap();
    door
}

/// What the package's documentation says of these calls. A refused write leaves what was there.
fn recorded() -> Vec<RecordedCall> {
    let call = |operation: &str, args: Json, reply| RecordedCall {
        operation: operation.into(),
        args: serde_json::from_value(args).unwrap(),
        reply,
    };
    let link = "https://exact.example/a";
    vec![
        call("readText", json!({}), Ok(json!({ "text": null }))),
        call(WRITE_URL, json!({ "url": link }), Ok(Json::Null)),
        call(WRITE_URL, json!({ "url": "no address" }), Err("INVALID_URL".into())),
        call("readText", json!({}), Ok(json!({ "text": link }))),
    ]
}

fn qualified(fixture: &[RecordedCall]) -> Result<QualifiedDouble, String> {
    qualify_double(&schema(), "default", ClipboardReducer, fixture, door)
}

type Seen = Arc<Mutex<BTreeSet<Result<(), String>>>>;

/// The clipboard's double, behind its own door, as the package that app.ts calls.
struct Clipboard {
    door: ModuleDoor,
    coordinators: HostCoordinatorRegistry,
    host: L1SessionHost<ClipboardReducer>,
    seen: Seen,
}

impl NativeModel for Clipboard {
    fn call(&mut self, request: LocalRequest) -> Result<Vec<u8>, CallFailure> {
        assert_eq!(request.operation, WRITE_URL);
        let args = Value::from_bytes(&request.args).unwrap();
        let Value::List(args) = &args else { panic!("{args:?}") };
        let Value::Record(options) = &args[0] else { panic!("{args:?}") };
        // The fields of a record are in the order of their names: `title`, then `url`.
        let url = options[1].as_str().unwrap();
        let args = BTreeMap::from([("url".into(), json!(url))]);
        let (origin, package) = (CallOrigin::UserGesture, &mut self.host);
        let (context, _) = package
            .call(
                &mut self.door,
                &mut self.coordinators,
                WRITE_URL,
                args,
                1,
                origin,
                true,
                true,
                None,
            )
            .unwrap();
        let reply = package.completed_replies[&context.request_id].clone().map(|_| ());
        self.seen.lock().unwrap().insert(reply.clone());
        match reply {
            Ok(()) => Ok(Value::Unit.to_bytes()),
            Err(code) => Err(CallFailure::new(CallFailureKind::Unavailable, code)),
        }
    }

    fn state_key(&self) -> Vec<u8> {
        self.host.state.session.to_string().into_bytes()
    }
}

fn build(_: TypeScriptInput) -> Result<Vec<u8>, String> {
    use exact_js_ibex_compile::{compile_bundle, BundleInput};
    let script = &r#"let finish, refuse;
function copy(url) {
  __exact_turn_host("PACKAGE#writeUrl", JSON.stringify({ url }));
  return new Promise((resolve, reject) => { finish = resolve; refuse = reject; });
}
function __exactLocalPump() {
  const reply = __exact_turn_host("poll", "");
  if (!reply) return false;
  if (reply.slice(2, 3) === "+") finish("copied");
  else refuse(Error(reply.slice(3)));
  return true;
}
export { copy, __exactLocalPump };"#
        .replace("PACKAGE", PACKAGE_ID);
    let range = script.find("export").unwrap()..script.len();
    let names = ["copy", "__exactLocalPump"].map(|name| (name.into(), name.into()));
    let bundle = BundleInput::admit(script, range.clone(), &names).unwrap();
    Ok(compile_bundle("app.ts", &bundle, Some(range)).unwrap().bytes)
}

/// The receipt of the app, and the outcomes that its clipboard gave.
fn walk(modeled: Vec<QualifiedDouble>) -> (Receipt, BTreeSet<Result<(), String>>) {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        std::fs::write(dir.path().join(path), text.replace("PACKAGE", PACKAGE_ID)).unwrap()
    };
    write(
        "app.json",
        r#"{"app":{"id":"test.copy","name":"Copy"},"packages":["PACKAGE"],"grants":["clipboard.write"]}"#,
    );
    write(
        "app.ts",
        "import { writeUrl } from \"PACKAGE\";\nexport const copy = async (url: string): Promise<string> => { await writeUrl({ url }); return \"copied\"; };\n",
    );
    write("app.contract", APP);
    write("app.test.contract", TESTS);
    let builder = AppBuilder { typescript: build, rust: |_, _| Ok(None), web: |_, _, _| false };
    let options = Options {
        depth: 2,
        build: Some(builder),
        modeled_protocols: modeled,
        ..Options::default()
    };
    let seen = Seen::default();
    let shared = seen.clone();
    let open = move || Clipboard {
        door: door(Binding::Double),
        coordinators: HostCoordinatorRegistry::default(),
        host: L1SessionHost::new(PACKAGE_ID, "default", Binding::Double, ClipboardReducer),
        seen: shared.clone(),
    };
    let receipt =
        verify_with_native(dir.path(), &options, exact_session::built_carrier(), open).unwrap();
    let seen = seen.lock().unwrap().clone();
    (receipt, seen)
}

#[test]
fn a_double_that_answers_as_its_fixture_does_covers_the_clipboard() {
    let (receipt, seen) = walk(vec![qualified(&recorded()).unwrap()]);
    assert_eq!(seen, BTreeSet::from([Ok(()), Err("INVALID_URL".into())]));
    let text = receipt.to_string();
    assert!(!text.contains("protocol-coverage"), "{text}");
    let assumed = format!("verified assuming protocol {PACKAGE_ID}@{} (double)", schema().version);
    assert!(receipt.world().contains(&assumed), "{text}");
    assert!(matches!(receipt.claim(Fact::Requests).outcome(), Outcome::Held { .. }), "{text}");
    for name in ["a link is copied", "a note is refused"] {
        let test = receipt.properties().iter().find(|p| p.to_string().starts_with(name)).unwrap();
        assert!(matches!(test.outcome(), Outcome::Held { .. }), "{text}");
    }
}

#[test]
fn a_fixture_without_the_refusal_leaves_coverage_incomplete() {
    let mut fixture = recorded();
    fixture.retain(|call| call.reply.is_ok());
    let refused = qualified(&fixture).unwrap_err();
    assert!(refused.contains("both a success and a refusal"), "{refused}");
    // The walk still sees both replies of the double. They prove no coverage.
    let (receipt, seen) = walk(Vec::new());
    assert_eq!(seen.len(), 2);
    let text = receipt.to_string();
    assert!(text.contains("protocol-coverage: not proven"), "{text}");
    let missing = format!("not modeled: native module `{PACKAGE_ID}`");
    assert!(receipt.world().iter().any(|line| line.starts_with(&missing)), "{text}");
}

#[test]
fn a_double_that_differs_from_its_fixture_is_not_qualified() {
    for (index, reply) in [(1, Err("INVALID_URL".into())), (2, Ok(Json::Null))] {
        let mut fixture = recorded();
        fixture[index].reply = reply;
        let refused = qualified(&fixture).unwrap_err();
        assert!(refused.contains(&format!("call {index}, `writeUrl`: the double answers")));
    }
}

/// The clipboard's double with its effects changed.
struct Changed(fn(&mut Vec<ReducerEffect>));

impl L1Reducer for Changed {
    fn initial_state(&self) -> ReducerState {
        ClipboardReducer.initial_state()
    }

    fn step(
        &self,
        state: &ReducerState,
        input: &ReducerInput,
        env: &StepEnv,
    ) -> (ReducerState, Vec<ReducerEffect>) {
        let (state, mut effects) = ClipboardReducer.step(state, input, env);
        (self.0)(&mut effects);
        (state, effects)
    }
}

#[test]
fn a_double_whose_door_trace_differs_is_not_qualified() {
    let double = Changed(|effects| {
        effects.push(ReducerEffect::Publish { name: "changed".into(), value: json!(true) })
    });
    let refused = qualify_double(&schema(), "default", double, &recorded(), door).unwrap_err();
    assert!(refused.starts_with("door-alphabet trace parity mismatch"), "{refused}");
}

#[test]
fn a_refusal_that_the_package_does_not_declare_is_no_coverage() {
    let double = Changed(|effects| {
        for effect in effects {
            if let ReducerEffect::Reply { result: Err(code), .. } = effect {
                *code = "NOT_DECLARED".into();
            }
        }
    });
    let mut fixture = recorded();
    fixture[2].reply = Err("NOT_DECLARED".into());
    let refused = qualify_double(&schema(), "default", double, &fixture, door).unwrap_err();
    assert!(refused.contains("declares no error `NOT_DECLARED`"), "{refused}");
}

/// A double answers for the operations that its fixture showed, not for the whole package.
#[test]
fn an_operation_outside_the_fixture_is_not_covered() {
    let double = [qualified(&recorded()).unwrap()];
    for (operation, complete) in [(WRITE_URL, true), ("writePng", false), ("readText", false)] {
        let calls = BTreeSet::from([operation.to_string()]);
        let reached = BTreeMap::from([(PACKAGE_ID.to_string(), calls)]);
        let coverage = ProtocolCoverage::evaluate(&reached, &double);
        assert_eq!(coverage.coverage_complete, complete, "{operation}");
    }
}

#[test]
fn independent_recordings_of_one_double_can_show_both_outcomes() {
    let calls = recorded();
    let accepted = &calls[..2];
    let refused = [calls[0].clone(), calls[2].clone()];
    assert!(qualified(accepted).is_err());
    assert!(qualified(&refused).is_err());
    assert!(qualified(&[accepted, &refused].concat()).unwrap_err().contains("call 2"));
    let sessions = [&calls[..2], &refused[..]];
    let qualify = |sessions: &[&[RecordedCall]]| {
        exact_module_doubles::qualify_sessions(
            &schema(),
            "default",
            ClipboardReducer,
            sessions,
            door,
        )
    };
    let double = qualify(&sessions).unwrap();
    assert!(double.covers(WRITE_URL));
    assert!(!double.covers("readText"));
    let changed = [calls[3].clone()];
    assert!(qualify(&[accepted, &refused, &changed]).unwrap_err().contains("session 2, call 0"));
    let next = std::cell::Cell::new(0);
    let mixed = exact_module_doubles::qualify_sessions(
        &schema(),
        "default",
        ClipboardReducer,
        &sessions,
        |binding| {
            let mut door = door(binding);
            if next.get() >= 2 {
                door.target = Target::Android;
            }
            next.set(next.get() + 1);
            door
        },
    );
    assert!(mixed.unwrap_err().starts_with("session 1, bind `"));
}

#[test]
fn separate_recordings_and_a_mount_qualify_one_double() {
    use exact_module_doubles::{qualify_sessions_with_views, RecordedMount};
    use exact_module_schema::local;

    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("app.json", r#"{"app":{"id":"test.desk","name":"Desk"},"packages":["local/desk"]}"#);
    write("modules/desk/web/index.mjs", "export function mount() {}");
    write(
        "modules/desk/module.contract",
        "module:\n  async writeUrl(url: string) -> unit\n  view desk-gauge:\n    prop level: number\n",
    );
    let mut schema = local::load(dir.path(), "local/desk", Target::Web).unwrap();
    schema.operations[0].errors.push("INVALID_URL".into());
    let provider = &schema.providers[0].name;
    let mount = |received| RecordedMount {
        view: "desk-gauge".into(),
        sent: BTreeMap::from([("level".into(), json!(2))]),
        received: BTreeMap::from([("level".into(), json!(received))]),
    };
    let qualify = |sessions: &[&[RecordedCall]], received| {
        let open = |binding| {
            let grants = SessionGrants::default();
            let mut door =
                ModuleDoor::new(1, 1, Target::Web, vec![schema.clone()], grants, false).unwrap();
            let slices = BTreeSet::from(["core".into()]);
            door.bind_package(
                &schema.package_id,
                provider,
                binding,
                slices,
                true,
                PermissionState::Granted,
            )
            .unwrap();
            door
        };
        let mounts = [mount(received)];
        qualify_sessions_with_views(&schema, provider, ClipboardReducer, sessions, &mounts, open)
    };
    let calls = recorded();
    let sessions = [&calls[1..2], &calls[2..3]];
    let tag = local::view_tag("local/desk", "desk-gauge");
    let covered = |double: QualifiedDouble| [double.covers(WRITE_URL), double.covers(&tag)];
    assert_eq!(covered(qualify(&sessions, 2).unwrap()), [true, true]);
    assert_eq!(covered(qualify(&sessions[..1], 2).unwrap()), [false, true]);
    assert_eq!(covered(qualify(&[], 2).unwrap()), [false, true]);
    assert!(qualify(&sessions, 3).unwrap_err().contains("mismatched properties"));
}

#[test]
fn a_local_view_needs_a_matching_record_of_the_mounted_properties() {
    use exact_module_doubles::{qualify_double_with_views, RecordedMount};
    use exact_module_schema::{local, ModuleSchema};

    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let write = |path: &str, text: &str| std::fs::write(app.join(path), text).unwrap();
    let gauge = "module:\n  view desk-gauge:\n    prop level: number\n";
    std::fs::create_dir_all(app.join("modules/desk/web")).unwrap();
    write("app.json", r#"{"app":{"id":"test.desk","name":"Desk"},"packages":["local/desk"]}"#);
    write("modules/desk/module.contract", gauge);
    write("modules/desk/web/index.mjs", "export function mount() {}");
    write(
        "app.contract",
        r#"use desk-gauge as desk-dial from "local/desk"
component App:
  view:
    desk-dial level=2 width=100 height=100
"#,
    );
    let load = || local::load(app, "local/desk", Target::Web).unwrap();
    let schema = load();
    let mut mount = RecordedMount {
        view: "desk-gauge".into(),
        sent: BTreeMap::from([("level".into(), json!(2))]),
        received: BTreeMap::from([("level".into(), json!(2))]),
    };
    let qualify = |schema: &ModuleSchema, mount: &RecordedMount, reference| {
        let provider = &schema.providers[0].name;
        let open = |binding| {
            let mut grants = SessionGrants::default();
            grants.capabilities.insert("clipboard.read".into());
            let mut door =
                ModuleDoor::new(1, 1, Target::Web, vec![schema.clone()], grants, false).unwrap();
            door.bind_package(
                &schema.package_id,
                provider,
                if binding == Binding::Fixture { reference } else { binding },
                BTreeSet::from(["core".into()]),
                true,
                PermissionState::Granted,
            )
            .unwrap();
            door
        };
        qualify_double_with_views(
            schema,
            provider,
            ClipboardReducer,
            &[],
            std::slice::from_ref(mount),
            open,
        )
    };
    let receipt = |modeled_protocols, platform| {
        exact_session_verify::verify(
            app,
            &Options { depth: 0, modeled_protocols, platform, ..Options::default() },
            exact_session::built_carrier(),
            None,
        )
        .unwrap()
    };
    let unproven = |result: Receipt| {
        assert!(result.to_string().contains("protocol-coverage: not proven"), "{result}");
    };
    unproven(receipt(vec![], None));
    let double = qualify(&schema, &mount, Binding::Fixture).unwrap();
    let result = receipt(vec![double.clone()], None);
    assert!(!result.to_string().contains("protocol-coverage"), "{result}");
    assert!(result.world().contains(&"verified assuming protocol local/desk@1 (double)".into()));
    assert!(result.exit_ok(), "{result}");
    unproven(receipt(vec![double.clone()], Some("ios")));

    for extra in ["    slot", "    command reset() once", "  requires clipboard.read"] {
        write("modules/desk/module.contract", &format!("{gauge}{extra}\n"));
        assert!(qualify(&load(), &mount, Binding::Fixture).is_err(), "{extra}");
    }
    write("modules/desk/module.contract", &format!("{gauge}    event change()\n"));
    assert!(qualify(&load(), &mount, Binding::Fixture).is_err());
    unproven(receipt(vec![double], None));
    assert!(qualify(&schema, &mount, Binding::Double).is_err());

    mount.received.insert("level".into(), json!(3));
    assert!(qualify(&schema, &mount, Binding::Fixture).is_err());
    mount.sent.clear();
    mount.received.clear();
    assert!(qualify(&schema, &mount, Binding::Fixture).is_err());
    mount.sent.insert("level".into(), json!("2"));
    mount.received = mount.sent.clone();
    assert!(qualify(&schema, &mount, Binding::Fixture).is_err());
}
