use super::*;
use crate::FixedMeasure;
use exact_engine_api::{SafeAreaInsets, Viewport};
use exact_js_ibex_compile::{compile_bundle, BundleInput};
use exact_plan::Value;
use exact_scene::Text;

// Keep the module declarations on the plan. Only the script opens the stream.
const PLAN: &str = r#"use samples, read from "local/counter"
component App:
  state live = true
  resource raw = samples() when false as shape string else empty()
  resource item = collect() when live as shape string else empty()
  resource echo = copyText(item) as shape string
  mutation saved as shape string
  action stop:
    live = false
  action ask:
    send saved = read(label="own")
  action start:
    send saved = collect()
  view:
    column:
      text `Echo: ${echo}`
      text `Saved: ${saved ?? ""}`
      button "Press" press=stop
"#;

const MODULE: &str = r#"
let done, fail;
function answer() {
  return new Promise((resolve, reject) => { done = resolve; fail = reject; });
}
function __exactLocalPump() {
  const reply = __exact_turn_host("poll", "");
  if (!reply) return false;
  const at = reply.indexOf(":") + 1;
  if (reply[at] === "+") done(JSON.parse(reply.slice(at + 1)));
  else fail(Error(reply));
  return true;
}
async function* samples() {
  const id = __exact_turn_host("@stream local/counter#samples", "{}");
  try { yield (await answer())[0]; }
  finally { __exact_turn_host("@close", id); }
}
function copyText(text) { return text; }
export { collect, copyText, __exactLocalPump };"#;

fn boot(collect: &str, worker: bool) -> Session {
    let contract = if worker {
        PLAN.replace("press=stop", "press=start")
            .replace("live = true", "live = false")
    } else {
        PLAN.to_owned()
    };
    boot_page(&contract, collect, worker)
}

fn boot_page(contract: &str, collect: &str, worker: bool) -> Session {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/native-calls-demo/app.contract");
    let plan = contract::compile_path_source(&path, contract).unwrap();
    let import = if worker {
        "import { fetch } from \"exact:http\";"
    } else {
        ""
    };
    let source = format!("{import}\n{collect}\n{MODULE}");
    let range = source.rfind("export {").unwrap()..source.len();
    let bindings =
        ["collect", "copyText", "__exactLocalPump"].map(|name| (name.into(), name.into()));
    let input = BundleInput::admit(&source, range.clone(), &bindings).unwrap();
    let input = if worker { input.with_http() } else { input };
    let mut code = compile_bundle("app.bundle.mjs", &input, Some(range)).unwrap();
    if worker {
        code = code.with_fetch_grants(&["net.fetch https://127.0.0.1:4433".into()]);
    }
    let mut session = Session::boot_with_kept_and_ibc(
        &plan.encode(),
        1,
        Viewport {
            width: 390.,
            height: 844.,
            font: 16.,
        },
        SafeAreaInsets::default(),
        FixedMeasure,
        None,
        Some(code.bytes),
    )
    .unwrap();
    #[cfg(exact_app_library)]
    session.install_no_app_libraries(0);
    session.take_and_acknowledge_delta().unwrap();
    session
}

fn press(session: &mut Session) {
    let scene = session.snapshot();
    let button = scene
        .all_reading_order()
        .into_iter()
        .find(|&id| scene.item(id).unwrap().node.kind == exact_scene::Kind::Button as u32)
        .unwrap();
    assert!(session.press(
        scene.header.revision,
        button,
        scene.item(button).unwrap().node.generation,
        2
    ));
}

fn shown(session: &Session, expected: &str) {
    let scene = session.snapshot();
    let texts: Vec<_> = scene
        .all_reading_order()
        .into_iter()
        .filter_map(|id| scene.row::<Text>(id).map(|(_, text)| text.as_str()))
        .collect();
    assert!(texts.contains(&expected), "{texts:?}");
}

fn reader(session: &mut Session) -> u64 {
    let bytes = session.take_local_calls();
    assert!(bytes.len() >= 20, "the script did not open a reader");
    assert_eq!(
        bytes.len(),
        4 + u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize
    );
    assert_eq!(&bytes[12..20], &u64::MAX.to_le_bytes());
    u64::from_le_bytes(bytes[4..12].try_into().unwrap())
}

fn revoked(id: u64) -> Vec<u8> {
    [8u32.to_le_bytes().as_slice(), &(-(id as i64)).to_le_bytes()].concat()
}

fn publish(session: &mut Session, id: u64) {
    assert_eq!(
        session.publish_local_sample(id, 1, &Value::from("first").to_bytes(), 1),
        Some(Verdict::Accepted)
    );
}

#[test]
fn late_sample_and_completion_cannot_answer_the_outer_call() {
    let mut session = boot(
        r#"async function collect() {
            for await (const value of samples()) break;
            __exact_turn_host("local/counter#read", '{"label":"own"}');
            return await answer();
        }"#,
        false,
    );
    let id = reader(&mut session);
    publish(&mut session, id);
    let late = Value::from("late").to_bytes();
    let sample = session.publish_local_sample(id, 2, &late, 2);
    let ended = session.complete_local_call(id, Some(late), 2);
    assert_eq!((sample, ended), (None, false));
    let requests = session.take_local_calls();
    let request = requests.strip_prefix(revoked(id).as_slice()).unwrap();
    let ticket = u64::from_le_bytes(request[4..12].try_into().unwrap());
    assert!(session.complete_local_call(ticket, Some(Value::from("own").to_bytes()), 3));
    session.take_and_acknowledge_delta().unwrap();
    shown(&session, "Echo: own");
}

#[test]
fn late_sample_cannot_publish_for_the_generator_that_closed_the_stream() {
    let mut session = boot(
        r#"async function* collect() {
            for await (const value of samples()) {
                yield value;
                break;
            }
            __exact_turn_host("local/counter#read", '{"label":"own"}');
            yield await answer();
        }"#,
        false,
    );
    let id = reader(&mut session);
    publish(&mut session, id);
    session.take_and_acknowledge_delta().unwrap();
    let pull = session.take_local_calls();
    let ticket = u64::from_le_bytes(pull[4..].try_into().unwrap());
    assert!(session.complete_local_call(ticket, Some(vec![]), 2));
    assert_eq!(
        session.publish_local_sample(id, 2, &Value::from("late").to_bytes(), 3),
        None
    );
    assert!(session.take_and_acknowledge_delta().is_none());
}

#[test]
fn first_yield_reaches_a_dependent_resource_in_the_boot_turn() {
    let session = boot(
        r#"async function* collect() {
            yield "ready";
            for await (const value of samples()) yield value;
        }"#,
        false,
    );
    shown(&session, "Echo: ready");
}

fn guarded_page(contract: &str) -> String {
    contract
        .replace("  home \"/\"", "  home \"/\"\n  room \"/room\":\n    when live else redirect login\n  login \"/login\"")
        .replace("when false as", "when top(nav).name == \"login\" as")
}

/// The mutation finishes inside the loader pump. Its continuation opens the login screen.
fn reset_in_pump() -> (Session, u64, u64) {
    let mut contract = guarded_page(
        r#"use samples, read from "local/counter"
routes nav:
  home "/"
component App:
  state live = true
  resource banner = samples() when false as shape string else empty()
  mutation note as shape string
  mutation ended as shape string then leave
  action start:
    send ended = copyText("done")
  action leave:
    live = false
    nav = reset(nav, path("login"))
    send note = read(label="new")
  view:
    column:
      button "Sign out" press=start
      if top(nav).name == "login":
        text `Banner: ${banner}`
        text `Note: ${note ?? ""}`
"#,
    );
    if cfg!(exact_hrefs) {
        contract.push_str(
            r##"        link href="https://example.com/login" color="#000000":
          text "Help"
"##,
        );
    }
    let mut session = boot_page(&contract, RETURN, false);
    let app = exact_core_engine::ExactApp::new(session.engine.shared_plan());
    session.engine.attach_app(app, true, || {});
    press(&mut session);
    assert_eq!(session.engine.url(), "/login");
    session.take_and_acknowledge_delta().unwrap();
    let tickets = frames(&mut session).into_iter().map(|id| id as u64);
    let ticket = |stream| {
        tickets
            .clone()
            .find(|id| session.local_calls.sequences.contains_key(id) == stream)
            .unwrap()
    };
    let (read, samples) = (ticket(false), ticket(true));
    (session, read, samples)
}

#[test]
fn login_after_mutation_receives_its_first_completion() {
    let (mut session, id, _) = reset_in_pump();
    assert!(session.complete_local_call(id, Some(Value::from("new").to_bytes()), 3));
    session.take_and_acknowledge_delta().unwrap();
    shown(&session, "Note: new");
}

#[test]
fn login_after_mutation_receives_its_first_sample() {
    let (mut session, _, id) = reset_in_pump();
    publish(&mut session, id);
    session.take_and_acknowledge_delta().unwrap();
    shown(&session, "Banner: first");
}

#[cfg(exact_hrefs)]
#[test]
fn login_after_mutation_opens_its_link_on_the_first_press() {
    let (mut session, _, _) = reset_in_pump();
    let scene = session.snapshot();
    let link = scene
        .all_reading_order()
        .into_iter()
        .find(|&id| scene.row::<exact_scene::Href>(id).is_some())
        .unwrap();
    let generation = scene.item(link).unwrap().node.generation;
    assert_eq!(
        session
            .press_or_external_href(scene.header.revision, link, generation, 3)
            .as_deref(),
        Some("https://example.com/login")
    );
}

enum ReplyFirst {
    Sample,
    Completion,
}

/// A window without a data actor shows a guarded page, and its sibling signs out.
fn fenced_window() -> (Session, u64) {
    let contract = guarded_page(&PLAN.replace(
        "component App:",
        "routes nav:\n  home \"/\"\ncomponent App:",
    ))
    .replace("when live as", "when top(nav).name == \"home\" as");
    let mut session = boot_page(&contract, RETURN, false);
    let app = exact_core_engine::ExactApp::new(session.engine.shared_plan());
    session.engine.attach_app(app.clone(), true, || {});
    let old = reader(&mut session);
    app.broadcast_fence(2, "/login".into());
    (session, old)
}

fn opens_samples(calls: &[u8]) -> bool {
    calls.windows(7).any(|name| name == b"samples")
}

/// The wake comes last and still asks for the drain that shows the login screen and starts its work.
fn wakes_to_the_login_screen(session: &mut Session, mut calls: Vec<u8>) {
    assert!(session.wake_window(4), "the wake skipped the drain");
    assert_eq!(session.engine.url(), "/login");
    session.take_and_acknowledge_delta();
    assert!(!session.has_pending_revision());
    calls.extend(session.take_local_calls());
    assert!(opens_samples(&calls), "login stream was not dispatched");
    assert!(!session.wake_window(5), "the window owes nothing more");
}

#[test]
fn a_sample_that_meets_the_fence_dispatches_login_work() {
    let (mut session, old) = fenced_window();
    observe_reply(&mut session, old, ReplyFirst::Sample);
    wakes_to_the_login_screen(&mut session, vec![]);
}

#[test]
fn a_completion_that_meets_the_fence_dispatches_login_work() {
    let (mut session, old) = fenced_window();
    observe_reply(&mut session, old, ReplyFirst::Completion);
    wakes_to_the_login_screen(&mut session, vec![]);
}

#[test]
fn local_calls_that_take_the_fence_leave_the_wake_a_drain() {
    let (mut session, _) = fenced_window();
    let calls = session.take_local_calls();
    wakes_to_the_login_screen(&mut session, calls);
}

#[test]
fn window_intents_that_take_the_fence_leave_the_wake_a_drain() {
    // An acknowledgement can drain the window before the wake runs.
    for acknowledged in [false, true] {
        let (mut session, _) = fenced_window();
        session.take_window_intents();
        if acknowledged {
            session.take_and_acknowledge_delta();
        }
        wakes_to_the_login_screen(&mut session, vec![]);
    }
}

#[test]
fn a_pump_that_takes_the_fence_leaves_the_wake_a_drain() {
    let (mut session, _) = fenced_window();
    session.pump_loader(3);
    wakes_to_the_login_screen(&mut session, vec![]);
}

#[test]
fn a_wake_owes_the_drain_until_the_login_screen_is_shown() {
    let (mut session, _) = fenced_window();
    assert!(session.wake_window(3));
    assert!(session.wake_window(3));
    session.take_delta().unwrap();
    assert!(session.rollback_failed_take());
    assert!(session.owes_drain);
    wakes_to_the_login_screen(&mut session, vec![]);
}

fn observe_reply(session: &mut Session, old: u64, reply: ReplyFirst) {
    let drain = match reply {
        ReplyFirst::Sample => {
            session.publish_local_sample(old, 1, &Value::from("late").to_bytes(), 3)
                == Some(Verdict::Cancelled)
        }
        ReplyFirst::Completion => session.complete_local_call(old, None, 3),
    };
    assert_eq!(session.engine.url(), "/login");
    assert!(
        !session.local_calls.pending.is_empty(),
        "login stream was not dispatched"
    );
    assert!(drain, "the host must draw the login screen");
}

const RETURN: &str = r#"async function collect() {
    for await (const value of samples()) return value;
}"#;

fn returned(session: &mut Session, id: u64, text: &str) {
    // The next drain would revoke even a reader whose close request went missing.
    assert!(matches!(session.local_calls.active[&id].1, Kind::Retired));
    assert_eq!(session.take_local_calls(), revoked(id));
    assert!(session.take_local_calls().is_empty());
    session.take_and_acknowledge_delta().unwrap();
    shown(session, text);
}

#[test]
fn returning_from_a_loop_closes_the_reader_with_the_reply() {
    let mut session = boot(RETURN, false);
    let id = reader(&mut session);
    publish(&mut session, id);
    returned(&mut session, id, "Echo: first");
}

#[cfg(exact_app_http)]
#[test]
fn returning_from_a_worker_loop_closes_the_reader_with_the_reply() {
    use std::sync::{mpsc, Arc};
    let mut session = boot(RETURN, true);
    let (post, events) = mpsc::channel();
    session.install_app_http(
        Arc::new(|_, _, _| None),
        Arc::new(move || {
            let _ = post.send(());
        }),
    );
    let wake = |session: &mut Session| {
        events
            .recv_timeout(std::time::Duration::from_secs(20))
            .unwrap();
        assert!(session.wake_app_http(3));
    };
    press(&mut session);
    wake(&mut session);
    let id = reader(&mut session);
    publish(&mut session, id);
    wake(&mut session);
    returned(&mut session, id, "Saved: first");
}

#[cfg(debug_assertions)]
#[test]
fn retiring_a_resource_at_a_yield_or_an_await_runs_finally_once() {
    for yielding in [false, true] {
        let mut session = boot(
            r#"async function* collect() {
                try { for await (const value of samples()) yield value; }
                finally { console.log("closed"); }
            }"#,
            false,
        );
        let id = reader(&mut session);
        let (_, script) = session.local_calls.scripts.values().next().unwrap();
        let console = script.observe_console().unwrap();
        let pull = if yielding {
            publish(&mut session, id);
            session.take_and_acknowledge_delta().unwrap();
            let pulls = session.take_local_calls();
            Some(u64::from_le_bytes(pulls[4..].try_into().unwrap()))
        } else {
            None
        };
        assert!(console().is_empty());
        press(&mut session);
        assert_eq!(session.take_local_calls(), revoked(id));
        assert!(!session.complete_local_call(id, None, 3));
        if let Some(ticket) = pull {
            assert!(!session.complete_local_call(ticket, Some(vec![]), 3));
        }
        assert!(session.take_local_calls().is_empty());
        assert_eq!(console(), ["[log] closed"]);
    }
}

fn frames(session: &mut Session) -> Vec<i64> {
    let bytes = session.take_local_calls();
    let (mut rest, mut ids) = (bytes.as_slice(), Vec::new());
    while let Some((length, tail)) = rest.split_first_chunk() {
        let (frame, tail) = tail.split_at(u32::from_le_bytes(*length) as usize);
        ids.push(i64::from_le_bytes(frame[..8].try_into().unwrap()));
        rest = tail;
    }
    ids
}

#[test]
fn each_key_of_a_resource_keeps_its_own_reader() {
    let keyed = PLAN
        .replace("state live = true", "state keys = [\"a\", \"b\"]")
        .replace(
            "collect() when live as shape string else empty()",
            "collect(key) for key in keys key=key as shape string",
        )
        .replace("copyText(item)", "copyText(item.join(\" \"))")
        .replace("live = false", "keys = [\"b\"]")
        .replace("send saved = collect()", "send saved = copyText(\"\")");
    let mut session = boot_page(
        &keyed,
        "async function* collect(key) { for await (const value of samples()) yield key + value; }",
        false,
    );
    let opened = frames(&mut session);
    let [a, b] = opened[..] else {
        panic!("{opened:?}")
    };
    let mut publish = |session: &mut Session, id: i64, value: &str| {
        let value = Value::from(value).to_bytes();
        session.publish_local_sample(id as u64, 1, &value, 1)
    };
    assert_eq!(publish(&mut session, b, "1"), Some(Verdict::Accepted));
    session.take_and_acknowledge_delta().unwrap();
    shown(&session, "Echo:  b1");
    assert_eq!(publish(&mut session, a, "2"), Some(Verdict::Accepted));
    session.take_and_acknowledge_delta().unwrap();
    shown(&session, "Echo: a2 b1");
    frames(&mut session);
    press(&mut session);
    session.take_and_acknowledge_delta().unwrap();
    shown(&session, "Echo: b1");
    assert_eq!(frames(&mut session), [-a]);
}

#[cfg(all(feature = "data-actor", not(exact_no_actor_modules)))]
mod actor_streams {
    use super::*;

    enum Scenario {
        Collect,
        Unguarded(u64),
        Window(u64),
        Keep(u64),
        Account(&'static str),
        Hide,
        Break,
        Immediate,
    }

    fn open(scenario: Scenario) -> (Session, impl Fn(&mut Session)) {
        use std::sync::{mpsc, Arc};
        let contract = PLAN
            .replace(
                "component App:",
                "routes nav:\n  home \"/\"\ncomponent App:",
            )
            .replace(
                "action stop:",
                "action resetClient:\n    nav = reset(nav, path(\"home\"))\n  action stop:",
            )
            .replace("send saved = collect()", "send saved = count()")
            .replace(
                "button \"Press\" press=stop",
                "button \"Press\" press=start\n      button \"Reset\" press=resetClient",
            );
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/native-calls-demo/app.contract");
        let dir;
        let (contract, path) = match scenario {
            Scenario::Keep(_) => (
                guarded_page(&contract)
                    .replace("collect() when live", "collect()")
                    .replace("when live else", "when item == \"ready\" else"),
                path,
            ),
            Scenario::Window(_) => (
                guarded_page(&contract)
                    .replace("when live as", "when top(nav).name == \"home\" as")
                    .replace("reset(nav, path(\"home\"))", "reset(nav, path(\"login\"))"),
                path,
            ),
            Scenario::Hide => (contract.replace("press=resetClient", "press=stop"), path),
            Scenario::Account(operation) => {
                dir = tempfile::tempdir().unwrap();
                let root = dir.path();
                let fixture = path.parent().unwrap();
                let mut manifest =
                    std::fs::read_to_string(fixture.join("../account/app.json")).unwrap();
                manifest.insert_str(1, r#""packages":["local/counter"],"#);
                std::fs::write(root.join("app.json"), manifest).unwrap();
                std::fs::create_dir_all(root.join("modules/counter")).unwrap();
                std::fs::copy(
                    fixture.join("modules/counter/module.contract"),
                    root.join("modules/counter/module.contract"),
                )
                .unwrap();
                (
                    contract
                        .replace("resource item = collect()", "resource other = collect(\"older\") as shape string\n  resource item = collect(\"recent\")")
                        .replace("routes nav:", "type Outcome = {}\nroutes nav:")
                        .replace(
                            "mutation saved",
                            "mutation ended as shape Outcome\n  mutation saved",
                        )
                        .replace(
                            "send saved = count()",
                            &format!("send ended = {operation}()"),
                        ),
                    root.join("app.contract"),
                )
            }
            _ => (contract, path),
        };
        let plan = contract::compile_path_source(&path, &contract).unwrap();
        let collect = match scenario {
            Scenario::Hide => {
                r#"async function collect() {
            try { for await (const value of samples()) return value; }
            catch (e) { return "cancelled"; }
            finally { calls = 10; }
        }"#
            }
            Scenario::Break => {
                r#"async function* collect() {
            let first;
            for await (const value of samples()) { first = value; break; }
            yield first;
            await new Promise(() => {});
        }"#
            }
            Scenario::Immediate => {
                r#"async function collect() {
            const id = __exact_turn_host("@stream local/counter#samples", "{}");
            __exact_turn_host("@close", id);
            return "closed";
        }"#
            }
            _ => {
                r#"async function collect() {
            let rows = "";
            try { for await (const value of samples()) rows += value; }
            catch (e) { return rows + "failed"; }
            return rows + "end";
        }"#
            }
        };
        let source = MODULE
            .replace(
                "yield (await answer())[0];",
                r#"
        while (true) {
            const row = await answer();
            if (!row.length) return;
            yield row[0];
            __exact_turn_host("@next", id);
        }"#,
            )
            .replace(
                "export { collect,",
                r#"
let calls = 0;
function count() { calls++; return "call " + calls; }
export { count, collect,"#,
            );
        let source = format!("{collect}\n{source}");
        let range = source.rfind("export {").unwrap()..source.len();
        let bindings =
            ["count", "collect", "copyText", "__exactLocalPump"].map(|s| (s.into(), s.into()));
        let input = BundleInput::admit(&source, range.clone(), &bindings).unwrap();
        let code = compile_bundle("app.bundle.mjs", &input, Some(range)).unwrap();
        let (tx, rx) = mpsc::channel();
        let mut session = Session::boot_with_inputs(
            &plan.encode(),
            match scenario {
                Scenario::Unguarded(id) | Scenario::Window(id) | Scenario::Keep(id) => id,
                _ => 1,
            },
            Viewport {
                width: 390.,
                height: 844.,
                font: 16.,
            },
            SafeAreaInsets::default(),
            FixedMeasure,
            crate::BootInputs {
                ibc: Some(code.bytes),
                data_actor: Some((
                    vec!["collect".into(), "count".into()],
                    Arc::new(move || {
                        let _ = tx.send(());
                    }),
                )),
                ..Default::default()
            },
        )
        .unwrap();
        #[cfg(exact_app_library)]
        session.install_no_app_libraries(0);
        #[cfg(exact_app_http)]
        session.install_app_http(Arc::new(|_, _, _| None), Arc::new(|| {}));
        session.take_and_acknowledge_delta();
        let wake = move |s: &mut Session| {
            rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
            s.wake_window(2);
            s.take_and_acknowledge_delta();
        };
        wake(&mut session);
        (session, wake)
    }

    fn second_button(session: &mut Session) {
        let scene = session.snapshot();
        let button = scene
            .all_reading_order()
            .into_iter()
            .filter(|&id| scene.item(id).unwrap().node.kind == exact_scene::Kind::Button as u32)
            .nth(1)
            .unwrap();
        assert!(session.press(
            scene.header.revision,
            button,
            scene.item(button).unwrap().node.generation,
            2
        ));
    }

    #[test]
    fn guarded_reset_retries_the_initiators_admitted_reader() {
        let (mut first, wake) = open(Scenario::Keep(1));
        let (mut second, wake_other) = open(Scenario::Keep(2));
        let app = exact_core_engine::ExactApp::new(first.engine.shared_plan());
        first.engine.attach_app(app.clone(), true, || {});
        second.engine.attach_app(app, false, || {});
        let old = reader(&mut first);
        let other = reader(&mut second);
        second_button(&mut first);
        assert!(second.wake_window(3));
        for (session, old, wake) in [(&mut first, old, wake), (&mut second, other, wake_other)] {
            assert!(session.data_actor.as_ref().unwrap().has_worker());
            wake(session);
            let frames = session.take_local_calls();
            let row = frames.strip_prefix(revoked(old).as_slice()).unwrap();
            assert_ne!(u64::from_le_bytes(row[4..12].try_into().unwrap()), old);
        }
    }

    #[test]
    fn an_unguarded_reset_leaves_the_sibling_client_and_reads_again() {
        let (mut first, wake) = open(Scenario::Unguarded(1));
        let (mut second, _) = open(Scenario::Unguarded(2));
        let app = exact_core_engine::ExactApp::new(first.engine.shared_plan());
        first.engine.attach_app(app.clone(), true, || {});
        second.engine.attach_app(app, false, || {});
        let old = reader(&mut first);
        press(&mut first);
        wake(&mut first);
        shown(&first, "Saved: call 1");

        second_button(&mut second);
        press(&mut first);
        let mut calls = first.take_local_calls();
        while !opens_samples(&calls) {
            wake(&mut first);
            calls.extend(first.take_local_calls());
        }
        assert!(calls.starts_with(&revoked(old)));
        shown(&first, "Saved: call 2");
    }

    #[test]
    fn sibling_sign_out_ends_the_client_before_the_next_call() {
        sign_out(None);
    }

    #[test]
    fn a_call_queued_as_the_sibling_signs_out_never_reaches_the_host() {
        let (mut session, _) = open(Scenario::Window(1));
        let app = exact_core_engine::ExactApp::new(session.engine.shared_plan());
        session.engine.attach_app(app.clone(), true, || {});
        app.broadcast_fence(2, "/login".into());
        let actor = session.data_actor.as_mut().unwrap();
        actor.starts_before_the_fence_is_applied(&session.engine);
        assert!(!opens_samples(&session.take_local_calls()));
        assert!(session.wake_window(3));
        assert!(!session.data_actor.as_ref().unwrap().has_worker());
    }

    #[test]
    fn sibling_sample_before_wake() {
        sign_out(Some(ReplyFirst::Sample));
    }

    #[test]
    fn sibling_completion_before_wake() {
        sign_out(Some(ReplyFirst::Completion));
    }

    fn sign_out(reply: Option<ReplyFirst>) {
        let (mut first, wake) = open(Scenario::Window(1));
        let (mut second, _) = open(Scenario::Window(2));
        let app = exact_core_engine::ExactApp::new(first.engine.shared_plan());
        first.engine.attach_app(app.clone(), true, || {});
        second.engine.attach_app(app, false, || {});
        let old = reader(&mut first);
        for n in 1..=2 {
            press(&mut first);
            wake(&mut first);
            shown(&first, &format!("Saved: call {n}"));
        }

        second_button(&mut second);
        if let Some(reply) = reply {
            observe_reply(&mut first, old, reply);
        } else {
            assert!(first.wake_window(3));
        }
        assert_eq!(first.engine.url(), "/login");
        assert!(!first.data_actor.as_ref().unwrap().has_worker());
        assert!(first.take_local_calls().starts_with(&revoked(old)));
        assert_eq!(
            first.publish_local_sample(old, 1, &Value::from("late").to_bytes(), 4),
            None
        );
        first.take_and_acknowledge_delta();
        press(&mut first);
        wake(&mut first);
        shown(&first, "Saved: call 1");
    }

    #[test]
    fn a_login_change_retires_the_reader_only_on_success() {
        for operation in ["exactSignOut", "exactSignIn"] {
            let (mut session, wake) = open(Scenario::Account(operation));
            wake(&mut session);
            let opened = frames(&mut session);
            assert_eq!(opened.len(), 2);
            assert_ne!(opened[0], opened[1]);
            for ok in [false, true] {
                press(&mut session);
                let bytes = session.take_local_calls();
                let id = u64::from_le_bytes(bytes[4..12].try_into().unwrap());
                let mut result = Value::Bool(ok).to_bytes();
                result.extend(Value::record(vec![]).to_bytes());
                assert!(session.complete_local_call(id, Some(result), 3));
                let closed = frames(&mut session);
                if ok {
                    assert_eq!(closed, [-opened[0], -opened[1]]);
                } else {
                    assert!(closed.is_empty());
                }
            }
            let late = Value::from("previous login").to_bytes();
            for id in opened {
                assert_eq!(session.publish_local_sample(id as u64, 1, &late, 4), None);
                assert!(!session.complete_local_call(id as u64, None, 4));
            }
        }
    }

    #[test]
    fn an_expired_login_ends_the_actor_stream_without_a_navigation_reset() {
        let (mut session, _) = open(Scenario::Collect);
        let old = reader(&mut session);
        session.account_signed_out(2);
        assert_eq!(session.take_local_calls(), revoked(old));
        assert!(!session.complete_local_call(old, None, 3));
    }

    #[test]
    fn hiding_the_last_caller_runs_its_finally() {
        let (mut session, wake) = open(Scenario::Hide);
        let old = reader(&mut session);
        second_button(&mut session);
        assert_eq!(session.take_local_calls(), revoked(old));
        press(&mut session);
        // The cancelled call and count each post a wake. A single drain may take both.
        wake(&mut session);
        wake(&mut session);
        shown(&session, "Saved: call 11");
    }

    #[test]
    fn closing_on_open_never_starts_the_provider() {
        let (mut session, _) = open(Scenario::Immediate);
        shown(&session, "Echo: closed");
        assert!(session.take_local_calls().is_empty());
    }

    fn first_sample(session: &mut Session) -> u64 {
        let id = reader(session);
        assert_eq!(
            session.publish_local_sample(id, 1, &Value::from("one").to_bytes(), 2),
            Some(Verdict::Accepted)
        );
        id
    }

    #[test]
    fn breaking_the_loop_revokes_the_reader() {
        let (mut session, wake) = open(Scenario::Break);
        // The generator opens before the first pull enters the loop.
        wake(&mut session);
        let old = first_sample(&mut session);
        wake(&mut session);
        shown(&session, "Echo: one");
        assert_eq!(session.take_local_calls(), revoked(old));
    }

    #[test]
    fn a_disconnect_while_answering_a_pull_ends_the_client() {
        for cancelled in [false, true] {
            let (mut session, wake) = open(Scenario::Collect);
            let old = first_sample(&mut session);
            assert!(session.answer_local_call(old, Ok(vec![]), 3));
            session
                .data_actor
                .as_mut()
                .unwrap()
                .disconnect_after_pull(cancelled);
            wake(&mut session);
            assert!(!session.data_actor.as_ref().unwrap().has_worker());
        }
    }

    #[test]
    fn actor_receives_eof_and_failure_between_pulls() {
        for (result, expected) in [
            (Ok(vec![]), "Echo: oneend"),
            (Err(Some("Unavailable offline")), "Echo: onefailed"),
        ] {
            let (mut session, wake) = open(Scenario::Collect);
            let old = first_sample(&mut session);
            assert!(session.answer_local_call(old, result, 3));
            assert!(!session.answer_local_call(old, Ok(vec![]), 3));
            wake(&mut session);
            assert!(session.take_local_calls().is_empty());
            wake(&mut session);
            shown(&session, expected);
        }
    }

    #[test]
    fn actor_pulls_one_sample_at_a_time_across_calls_and_reset() {
        let (mut session, wake) = open(Scenario::Collect);
        let old = reader(&mut session);

        for n in 1..=3 {
            press(&mut session);
            wake(&mut session);
            shown(&session, &format!("Saved: call {n}"));
            assert!(session.take_local_calls().is_empty());
        }
        second_button(&mut session);
        let frames = session.take_local_calls();
        let rest = frames.strip_prefix(revoked(old).as_slice()).unwrap();
        assert_eq!(
            session.publish_local_sample(old, 1, &Value::from("late").to_bytes(), 2),
            None
        );
        wake(&mut session);
        let id = if rest.is_empty() {
            reader(&mut session)
        } else {
            u64::from_le_bytes(rest[4..12].try_into().unwrap())
        };
        assert_ne!(old, id);
        let mut rows = String::new();
        for n in 1..=40 {
            let row = format!("{n},");
            let bytes = Value::from(row.as_str()).to_bytes();
            assert_eq!(session.publish_local_sample(id, n + 1, &bytes, 2), None);
            assert_eq!(
                session.publish_local_sample(id, n, &bytes, 2),
                Some(Verdict::Accepted)
            );
            // Even the right sequence must wait for a pull from the loop.
            assert_eq!(session.publish_local_sample(id, n + 1, &bytes, 2), None);
            rows.push_str(&row);
            wake(&mut session);
            let frame = session.take_local_calls();
            assert_eq!(
                frame,
                [
                    16u32.to_le_bytes().as_slice(),
                    &(-(id as i64)).to_le_bytes(),
                    &2u64.to_le_bytes()
                ]
                .concat()
            );
            if n == 20 {
                press(&mut session);
                wake(&mut session);
                shown(&session, "Saved: call 1");
            }
        }
        assert!(session.answer_local_call(id, Err(Some("Unavailable offline")), 3));
        wake(&mut session);
        shown(&session, &format!("Echo: {rows}failed"));
    }
}

#[cfg(all(
    feature = "data-actor",
    not(exact_no_actor_modules),
    not(exact_core_product)
))]
#[test]
fn page_reads_a_stream_beside_a_session_client_and_device_collection() {
    use std::{
        fs,
        sync::{mpsc, Arc},
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("modules/counter/android")).unwrap();
    fs::write(root.join("modules/counter/android/Counter.kt"), "").unwrap();
    fs::write(
        root.join("modules/counter/module.contract"),
        "module:\n  stream samples: string lossless(2)\n",
    )
    .unwrap();
    fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"example.reader","name":"Reader"},"packages":["local/counter"],"dataActor":{"scope":"session-reset","sources":["other"]}}"#,
    ).unwrap();
    let source = format!("{RETURN}\n{MODULE}").replace("copyText", "other");
    fs::write(root.join("app.ts"), &source).unwrap();
    let path = root.join("app.contract");
    fs::write(
        &path,
        r#"use samples from "local/counter"
type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (title)
component App:
  resource raw = samples() when false as shape string else empty()
  resource item = collect() as shape string else empty()
  resource client = other("ready") as shape string else empty()
  view:
    column:
      text `Client: ${client}`
      text `Item: ${item}`
      list virtualized=true height=192 estimated-item-height=48:
        for note in notes:
          row height=48:
            text note.title
"#,
    )
    .unwrap();
    let contract::PortCompiled::Collection(built) =
        contract::compile_path_ported_for_target(&path, "android").unwrap()
    else {
        panic!()
    };
    let app = crate::window::AndroidApp::from_bytes(&built.plan.plan().encode()).unwrap();
    let files = tempfile::tempdir().unwrap();
    app.keep_collection(&built.envelope, files.path()).unwrap();

    let range = source.rfind("export {").unwrap()..source.len();
    let bindings = ["collect", "other", "__exactLocalPump"].map(|name| (name.into(), name.into()));
    let input = BundleInput::admit(&source, range.clone(), &bindings).unwrap();
    let code = compile_bundle("app.bundle.mjs", &input, Some(range)).unwrap();
    let (tx, rx) = mpsc::channel();
    let notify = move || {
        let _ = tx.send(());
    };
    let mut session = Session::new_in_app_with_hook(
        &app,
        1,
        true,
        false,
        "/",
        None,
        crate::BootInputs {
            ibc: Some(code.bytes),
            data_actor: Some((vec!["other".into()], Arc::new(notify.clone()))),
            ..Default::default()
        },
        Viewport {
            width: 390.,
            height: 844.,
            font: 16.,
        },
        SafeAreaInsets::default(),
        FixedMeasure,
        notify,
        |_| Ok(()),
    )
    .unwrap();
    #[cfg(exact_app_library)]
    session.install_no_app_libraries(0);
    #[cfg(exact_app_http)]
    session.install_app_http(Arc::new(|_, _, _| None), Arc::new(|| {}));
    while session
        .snapshot()
        .all_reading_order()
        .into_iter()
        .all(|id| {
            session
                .snapshot()
                .row::<Text>(id)
                .is_none_or(|(_, text)| text.as_str() != "Client: ready")
        })
    {
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        session.wake_window(1);
        session.take_and_acknowledge_delta();
    }
    let id = reader(&mut session);
    publish(&mut session, id);
    session.take_and_acknowledge_delta();
    shown(&session, "Item: first");
}
