use super::*;
use crate::answer::{Mail, Mailbox};
use exact_module_schema::{local, Target};
use std::{fs, sync::mpsc, time::Duration};

const LIMIT: Duration = Duration::from_secs(5);

fn fixture() -> (Plan, ModuleSchema) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let module = root.join("modules/meter");
    fs::create_dir_all(module.join("linux")).unwrap();
    fs::write(module.join("linux/lib.rs"), "// boundary double").unwrap();
    fs::write(
        module.join("module.contract"),
        "module:\n  async read(value: string, count: number) -> string\n",
    )
    .unwrap();
    fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"test.meter","name":"Meter"},"packages":["local/meter"]}"#,
    )
    .unwrap();
    let path = root.join("app.contract");
    fs::write(
        &path,
        r#"use read as sample from "local/meter"

component App:
  mutation result as shape string then accept
  state status = "empty"
  action start:
    send result = sample(value="sample", count=2)
  action accept:
    match result:
      some(text):
        status = text
      none:
        status = "failed"
  view:
    column:
      button "Read" press=start testId="start"
      text status testId="status"
"#,
    )
    .unwrap();
    let plan = contract::compile_path(&path).unwrap();
    (
        Plan::decode(&plan.encode()).unwrap(),
        local::load(root, "local/meter", Target::Linux).unwrap(),
    )
}

struct Meter;
impl Service for Meter {
    fn invoke(&mut self, ctx: &Context, operation: &str, args: &Fields) -> Result<Json, String> {
        assert_eq!(operation, "read");
        assert_eq!(ctx.call.session_id, 1);
        assert!(!ctx.cancelled());
        let name = args["value"].as_str().unwrap();
        Ok(format!("{} {name}", args["count"].as_f64().unwrap()).into())
    }
}

#[test]
fn seeded_call_delivers_the_qualified_export_and_its_sorted_record() {
    let (plan, schema) = fixture();
    let calls = Services::start(
        &plan,
        vec![Package {
            schema,
            open: Box::new(|| Box::new(Meter)),
        }],
    )
    .unwrap();
    let mut host = crate::Host::boot(plan, "/", calls, (), (480, 360)).unwrap();
    let (wake, ready) = mpsc::channel();
    host.wake_with(Box::new(move || {
        let _ = wake.send(());
    }));
    host.frame().unwrap();
    assert_eq!(host.text("status").as_deref(), Some("empty"));
    host.press(host.find("start").unwrap()).unwrap();
    ready.recv_timeout(LIMIT).unwrap();
    host.settle().unwrap();
    host.frame().unwrap();
    assert_eq!(host.text("status").as_deref(), Some("2 sample"));
}

struct Held {
    entered: mpsc::Sender<String>,
    release: mpsc::Receiver<()>,
}
impl Service for Held {
    fn invoke(&mut self, ctx: &Context, _: &str, args: &Fields) -> Result<Json, String> {
        let name = args["value"].as_str().unwrap();
        self.entered.send(name.into()).unwrap();
        match name {
            "running" => {
                self.release.recv_timeout(LIMIT).unwrap();
                assert!(ctx.cancelled());
            }
            "panic" => panic!("provider failed"),
            "invalid" => return Ok(Json::Bool(false)),
            _ => {}
        }
        Ok(name.into())
    }
}

struct Driver {
    services: Services,
    source: String,
    entered: mpsc::Receiver<String>,
    release: mpsc::Sender<()>,
    mail: Arc<Mailbox>,
    ready: mpsc::Receiver<()>,
}
impl Driver {
    fn new() -> Self {
        let (plan, schema) = fixture();
        let (entered, events) = mpsc::channel();
        let (send, release) = mpsc::channel();
        let package = Package {
            schema,
            open: Box::new(move || Box::new(Held { entered, release })),
        };
        let services = Services::start(&plan, vec![package]).unwrap();
        let source = services.exports.keys().next().unwrap().clone();
        let mail = Arc::new(Mailbox::default());
        let (notify, ready) = mpsc::channel();
        mail.wake_with(Box::new(move || {
            let _ = notify.send(());
        }));
        Self {
            services,
            source,
            entered: events,
            release: send,
            mail,
            ready,
        }
    }
    fn send(&mut self, id: u64, name: &str) {
        let args = Value::record(vec![Value::Number(2.), Value::str(name)]);
        self.services
            .call(&self.source, &[args], Answer::to(id, self.mail.clone()));
    }
    fn reply(&self, id: u64) -> Result<Value, String> {
        self.ready.recv_timeout(LIMIT).unwrap();
        let [Mail::Called(key, reply)]: [Mail; 1] =
            self.mail.take().try_into().ok().expect("one reply")
        else {
            panic!("expected module reply")
        };
        assert_eq!(id, key);
        reply
            .map(|bytes| Value::from_bytes(&bytes).unwrap())
            .map_err(|e| e.message)
    }
}

#[test]
fn seeded_retired_calls_keep_their_slots_and_cannot_answer_the_next_request() {
    let mut d = Driver::new();
    d.send(1, "running");
    assert_eq!(d.entered.recv_timeout(LIMIT).unwrap(), "running");
    d.services.cancel(1);
    for key in 2..CAPACITY as u64 {
        d.send(key, "queued");
        d.services.cancel(key);
    }
    d.send(100, "next");
    d.send(101, "excess");
    assert!(d.reply(101).unwrap_err().contains("busy"));
    d.release.send(()).unwrap();
    assert_eq!(d.entered.recv_timeout(LIMIT).unwrap(), "next");
    assert_eq!(d.reply(100).unwrap(), Value::str("next"));
    assert_eq!(
        d.services.shared.lock().unwrap().door.pending_call_count(),
        0
    );
}

#[test]
fn seeded_wrong_reply_is_refused_and_a_panicking_owner_is_retired() {
    let mut d = Driver::new();
    d.send(1, "invalid");
    assert!(d.reply(1).unwrap_err().contains("reply refused"));
    assert_eq!(
        d.services.shared.lock().unwrap().door.pending_call_count(),
        0
    );
    d.send(2, "panic");
    assert!(d.reply(2).unwrap_err().contains("panicked"));
    d.send(3, "later");
    assert!(d.reply(3).unwrap_err().contains("retired"));
    assert_eq!(
        d.entered.try_iter().collect::<Vec<_>>(),
        ["invalid", "panic"]
    );
}
