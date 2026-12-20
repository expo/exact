use super::*;
use exact_engine_api::{Calls, Platform};
use exact_js_ibex_compile::compile_module;
use exact_plan::{builder::PlanBuilder, TypeKind, Value};
use exact_scene::Metrics;

struct Fixed;
impl Platform for Fixed {
    fn measure(&self, _: &str, size: f32, _: f32) -> Metrics {
        Metrics {
            width: size,
            height: size,
            baseline: size,
        }
    }
}

const SOURCE: &str = r#"
let n = 0;
const pending = new Map();
export function count(input) {
  if (input === "spin") while (true) {}
  if (input === "wait") {
    const id = __exact_turn_host("local/probe#wait", "{}");
    const before = ++n;
    return new Promise(resolve => pending.set(id, value => resolve(before + value)));
  }
  return ++n;
}
export function __exactLocalPump() {
  const text = __exact_turn_host("poll", "");
  if (!text) return false;
  const [id, value] = text.split(":");
  pending.get(id)(Number(value));
  pending.delete(id);
  return true;
}
export function plain() { return ++n; }
"#;

struct Host {
    engine: CoreEngine,
    jobs: modules::Jobs,
    runtime: Runtime,
    batch: Batch,
    login: actor::Login,
    requests: mpsc::Receiver<modules::Dispatch>,
}

fn plan() -> Vec<u8> {
    let mut plan = PlanBuilder::from_plan(
        contract::compile(
            r#"
routes nav:
  home "/"
component App:
  resource a = count("next") as shape number else empty()
  resource b = plain() as shape number else empty()
  view:
    text `${a} ${b}`
"#,
        )
        .unwrap(),
    );
    let number = plan.primitive(TypeKind::Number);
    let wait = plan.source("wait", &[], number);
    plan.module(
        wait,
        ("probe", "local/probe"),
        "wait",
        true,
        false,
        "",
        "",
        "",
    );
    plan.finish().unwrap().encode()
}

fn host(session: u64, source: &str) -> Host {
    let plan = plan();
    let code = compile_module("app.ts", source).unwrap().bytes;
    let mut engine =
        crate::core_engine(&plan, session, Box::new(Fixed), crate::DEFAULT_VIEWPORT).unwrap();
    engine.open("/").unwrap();
    let batch = engine.take_calls();
    assert_eq!(batch.len(), 2);
    let login = actor::Login::default();
    let actor = actor::Actor::new("count", login.clone(), &code).unwrap();
    assert_eq!(actor.vm.live_vm_count(), 0);
    let runtime = Runtime {
        ibex: crate::ibex_carrier::AppleIbexCarrier::open(
            &plan,
            code,
            exact_js_api::EngineConfig {
                runaway_timeout_ms: 150,
                ..Default::default()
            },
        ),
    };
    let (tx, requests) = mpsc::channel();
    Host {
        engine,
        jobs: modules::Jobs::new(tx, actor),
        runtime,
        batch,
        login,
        requests,
    }
}

fn value(n: f64) -> Reply {
    Reply::Called(Ok(Value::Number(n).to_bytes()))
}

impl Host {
    fn expect(&mut self, n: f64) {
        let replies = self
            .jobs
            .start(&mut self.runtime, self.batch.clone(), self.login.capture());
        assert_eq!(replies.len(), 2);
        for ((_, reply), call) in replies.into_iter().zip(&self.batch) {
            assert_eq!(
                reply,
                value(if call.source == "count" { n } else { 1. }),
                "{}",
                call.source
            );
        }
    }

    fn invoke(&mut self, index: usize, input: &str) -> Answers {
        let mut call = self.batch[index].clone();
        call.source = "count".into();
        call.args = Value::list(vec![Value::str(input)]).to_bytes();
        self.jobs
            .start(&mut self.runtime, vec![call], self.login.capture())
    }

    fn parked(&mut self, index: usize) -> modules::Completion {
        assert!(self.invoke(index, "wait").is_empty());
        let (tx, rx) = mpsc::channel();
        let nested = self.requests.try_recv().unwrap().bind(tx);
        (nested.complete.send)(Some(Ok(Value::Number(10.).to_bytes())));
        let Request::Complete(reply) = rx.try_recv().unwrap() else {
            panic!()
        };
        reply
    }
}

#[test]
fn seeded_data_actor_isolates_sibling_and_login() {
    let mut a = host(1, SOURCE);
    a.expect(1.);
    a.expect(2.);
    host(2, SOURCE).expect(1.);
    a.expect(3.);
    let late = a.parked(0);
    let stale = a.login.capture();
    assert!(stale.live(&a.engine));
    assert_eq!(a.engine.reset("/"), exact_engine_api::Verdict::Accepted);
    assert!(!stale.live(&a.engine));
    a.login.advance(a.engine.seen_auth_epoch());
    assert_eq!(a.jobs.actor.reset(a.login.clone()).len(), 1);
    assert_eq!(a.jobs.actor.vm.live_vm_count(), 0);
    a.expect(1.);
    assert!(a.jobs.complete(late).is_empty());
    a.expect(2.);
    assert_eq!(a.jobs.actor.vm.account_partition_epoch(), 1);
}

#[test]
fn seeded_data_actor_replacement_retires_calls_on_reload_update_and_rollback() {
    use std::time::Duration;
    unsafe extern "C" fn notify(_: *mut c_void, _: bool) {}
    unsafe extern "C" fn release(_: *mut c_void) {}

    let batch = host(1, SOURCE).batch;
    let plan = plan();
    let changed = SOURCE.replace("return ++n;", "return n++ * 2 + 1;");
    let mut late = None;
    for (source, second) in [
        (SOURCE, 2.),
        (SOURCE, 2.),
        (changed.as_str(), 3.),
        (SOURCE, 2.),
    ] {
        let bytes = compile_module("app.ts", source).unwrap().bytes;
        let wake = Wake {
            context: std::ptr::null_mut(),
            notify,
            release,
        };
        let worker = Worker::start(
            BootBytes::from(plan.as_slice()),
            bytes,
            String::new(),
            wake,
            "count",
        )
        .unwrap();
        if let Some(nested) = late.take() {
            let nested: crate::app_modules::Nested<Ticket> = nested;
            assert!(!nested.complete.actor.as_ref().unwrap().current());
            (nested.complete.send)(Some(Ok(Value::Number(10.).to_bytes())));
        }
        let send = |calls| {
            worker
                .requests
                .send(Request::Calls(calls, worker.login.capture()))
                .unwrap()
        };
        let limit = Duration::from_secs(10);
        for n in [1., second] {
            send(batch.clone());
            let output = worker.replies.recv_timeout(limit).unwrap();
            assert_eq!(output.answers.len(), 2);
            for ((_, reply), call) in output.answers.into_iter().zip(&batch) {
                assert_eq!(reply, value(if call.source == "count" { n } else { 1. }));
            }
        }
        let mut call = batch.iter().find(|c| c.source == "count").unwrap().clone();
        call.args = Value::list(vec![Value::str("wait")]).to_bytes();
        send(vec![call]);
        late = Some(
            worker
                .nested
                .recv_timeout(limit)
                .unwrap()
                .bind(worker.requests.clone()),
        );
    }
}

#[test]
fn seeded_data_actor_matches_tickets_across_awaits() {
    for reverse in [false, true] {
        let mut h = host(1, SOURCE);
        let mut pending = [(0, h.parked(0)), (1, h.parked(1))];
        if reverse {
            pending.reverse();
        }
        for (i, reply) in pending {
            let replies = h.jobs.complete(reply);
            assert_eq!(replies.len(), 1);
            assert_eq!(
                CoreEngine::info(&replies[0].0),
                CoreEngine::info(&h.batch[i].capability)
            );
            assert_eq!(replies[0].1, value(11. + i as f64));
        }
        h.expect(3.);
    }
}

#[test]
fn seeded_data_actor_timeout_fails_neighbors_and_rejects_queued_work() {
    let mut h = host(1, SOURCE);
    let late = h.parked(0);
    let queued = h.login.capture();
    let errors = h.invoke(1, "spin");
    assert_eq!(errors.len(), 2);
    for (_, reply) in errors {
        assert!(
            matches!(reply, Reply::Called(Err(e)) if e.message.contains("count") && e.message.contains("timeout"))
        );
    }
    assert_eq!(h.jobs.actor.vm.live_vm_count(), 0);
    let answers = h.jobs.start(&mut h.runtime, h.batch.clone(), queued);
    assert!(answers
        .iter()
        .any(|(_, r)| matches!(r, Reply::Called(Err(e)) if e.message.contains("retired"))));
    assert!(h.jobs.complete(late).is_empty());
    h.expect(1.);
}
