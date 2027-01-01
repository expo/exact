//! `exactBodyFrom` in JavaScript: option validation, deadline exclusion, and actor progress.
use super::*;
use exact_js_api::ExecutionMode;
use exact_js_ibex::{upload as js_upload, IbexActorRuntime, JsHttpTransport};
use exact_service_http::upload;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::time::Duration;

pub(super) const ORIGIN: &str = "net.fetch https://api.example.test";
const FILES: &str = "fs.read app:/tmp";

/// One app file on disk, and a server that answers each hop.
struct Files {
    dir: PathBuf,
    sent: Mutex<Vec<(String, Vec<u8>)>>,
    takes: Duration,
}

/// 0, 1, 2, ... so that every position tells which byte it is.
fn bytes(range: std::ops::Range<usize>) -> Vec<u8> {
    range.map(|i| (i % 251) as u8).collect()
}

impl Files {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("exact-upload-vm-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clip"), bytes(0..1000)).unwrap();
        Self {
            dir,
            sent: Default::default(),
            takes: Duration::ZERO,
        }
    }

    fn sent(&self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl HttpTransport for Files {
    fn resolve_ips(&self, _: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }

    fn open_file(&self, _: &str) -> Result<upload::AppFile, String> {
        let file = std::fs::File::open(self.dir.join("clip")).map_err(|e| e.to_string())?;
        upload::whole(file)
    }

    fn send_hop(
        &self,
        req: &HttpRequest,
        _: IpAddr,
        _: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
    ) -> Result<HttpResponse<Box<dyn std::io::Read>>, CarrierError> {
        std::thread::sleep(self.takes);
        let mut body = req.body.clone();
        if let Some(part) = &req.file {
            assert!(body.is_empty());
            body.resize(part.len as usize, 0);
            part.file.read_exact_at(&mut body, part.start).unwrap();
            part.progress.record(part.len);
        }
        let sent = (format!("{} {}", req.method.as_str(), req.url), body);
        self.sent.lock().unwrap().push(sent);
        Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: Box::new(std::io::Cursor::new(b"hello".to_vec())),
        })
    }
}

impl JsHttpTransport for Files {
    fn file_bodies(&self) -> Result<js_upload::Read, &'static str> {
        Ok(js_upload::read)
    }
}

const SOURCE: &str = r#"import { fetch } from "exact:http";
const url = "https://api.example.test/part";
let reads = 0;
const once = { path: "app:/tmp/clip", get start() { reads += 1; return 10; }, end: 20 };
const calls = {
    range: () => fetch(url, { method: "PUT", exactBodyFrom: once }).status + "/" + reads,
    path: () => fetch(url, { method: "PUT", exactBodyFrom: "app:/tmp/clip" }).status,
    fraction: () => fetch(url, { method: "PUT", exactBodyFrom: { path: "app:/tmp/clip", start: 1.5 } }),
    negative: () => fetch(url, { method: "PUT", exactBodyFrom: { path: "app:/tmp/clip", end: -1 } }),
    huge: () => fetch(url, { method: "PUT", exactBodyFrom: { path: "app:/tmp/clip", end: 2 ** 53 } }),
    text: () => fetch(url, { method: "PUT", exactBodyFrom: { path: "app:/tmp/clip", start: "7" } }),
    nowhere: () => fetch(url, { method: "PUT", exactBodyFrom: { start: 1 } }),
    outside: () => fetch(url, { method: "PUT", exactBodyFrom: "/etc/hosts" }),
    both: () => fetch(url, { method: "PUT", exactBodyFrom: "app:/tmp/clip", body: "" }),
    get: () => fetch(url, { exactBodyFrom: "app:/tmp/clip" }),
    bytes: () => fetch(url, { method: "PUT", body: "x" }).status,
};
function send(name) {
    try { return "" + calls[name](); } catch (e) { return e.name + ": " + e.message; }
}
export { send };"#;

pub(super) fn module(source: &str, grants: &[&str]) -> Vec<u8> {
    let range = source.rfind("export {").unwrap()..source.len();
    let names = source[range.clone()]
        .trim_start_matches("export { ")
        .trim_end_matches(" };")
        .split(", ")
        .map(|name| (name.to_owned(), name.to_owned()))
        .collect::<Vec<_>>();
    let input = exact_js_ibex_compile::BundleInput::admit(source, range.clone(), &names)
        .unwrap()
        .with_http();
    let lines: Vec<String> = grants.iter().map(|g| g.to_string()).collect();
    exact_js_ibex_compile::compile_bundle("app.bundle.mjs", &input, Some(range))
        .unwrap()
        .with_fetch_grants(&lines)
        .bytes
}

fn app(transport: &Arc<impl JsHttpTransport + 'static>, config: EngineConfig) -> IbexAppCarrier {
    app_of(module(SOURCE, &[ORIGIN, FILES]), transport, config)
}

/// An app whose action sends `sent` through the export `send`.
pub(super) fn app_of(
    bytecode: Vec<u8>,
    transport: &Arc<impl JsHttpTransport + 'static>,
    config: EngineConfig,
) -> IbexAppCarrier {
    let mut b = PlanBuilder::new(0, 0);
    let text = b.primitive(TypeKind::String);
    b.source("send", &[text], text);
    let maybe = b.option(text);
    let none = b.constant(&Value::Option(None));
    let slot = b.slot("sent", maybe, none);
    let target = b.mutation("sent", slot, text);
    let (source, name) = (b.str("send"), b.str("range"));
    let mut asm = Asm::new();
    asm.op(exact_plan::Opcode::Str, &[exact_plan::asm::Arg::Str(name)])
        .send(target, source, 1);
    let code = b.code(asm);
    b.action("go", &[], &[], code);
    IbexAppCarrier::from_plan(b.finish().unwrap(), bytecode, config)
        .unwrap()
        .with_http_transport(transport.clone())
        .unwrap()
}

#[test]
fn a_host_without_a_file_sender_says_what_to_do() {
    let transport = Arc::new(Recorded::default());
    let mut app = app(&transport, EngineConfig::default());
    let refused = call(&mut app, "sent", "send", vec![Value::str("path")]);
    assert!(refused.contains("Send bytes in `body`"), "{refused}");
    assert!(transport.requests.lock().unwrap().is_empty());
}

#[test]
fn a_call_reads_its_part_once_and_names_a_wrong_value() {
    let files = Arc::new(Files::new("options"));
    let mut app = app(&files, EngineConfig::default());
    let mut send = |name: &str| call(&mut app, "sent", "send", vec![Value::str(name)]);
    assert_eq!(send("range"), "200/1");
    assert_eq!(files.sent()[0].1, bytes(10..20));
    assert_eq!(send("path"), "200");
    assert_eq!(files.sent()[0].1.len(), 1000);
    for (name, why) in [
        ("fraction", "start must be a whole number of bytes, not 1.5"),
        ("negative", "end must be a whole number of bytes, not -1"),
        ("huge", "not 9007199254740992"),
        ("text", "start must be a whole number of bytes, not 7"),
        ("nowhere", "an app:/ path or { path, start, end }"),
        ("outside", "must be an app:/ path"),
        ("both", "one body"),
        ("get", "GET or HEAD"),
    ] {
        let refused = send(name);
        assert!(
            refused.starts_with("TypeError: ") && refused.contains(why),
            "{name}: {refused}"
        );
    }
    assert!(files.sent().is_empty());
}

/// The call's time limit stops code that never ends. A body on a slow network is not that.
#[test]
fn a_slow_upload_does_not_use_up_the_calls_time() {
    let mut files = Files::new("deadline");
    files.takes = Duration::from_millis(600);
    let files = Arc::new(files);
    let config = EngineConfig {
        runaway_timeout_ms: 300,
        ..Default::default()
    };
    let mut app = app(&files, config);
    let mut send = |name: &str| call(&mut app, "sent", "send", vec![Value::str(name)]);
    assert_eq!(send("path"), "200");
    assert_eq!(send("bytes"), "200");
}

#[test]
fn an_actor_reads_how_much_of_the_part_has_gone_out() {
    let mut plan = PlanBuilder::new(0, 0);
    let text = plan.primitive(TypeKind::String);
    plan.source("send", &[text], text);
    plan.source("progress", &[text], text);
    plan.source("open", &[text], text);
    let source = r#"import { fetch, uploadProgress } from "exact:http";
function open(path) { return send(path, true); }
async function send(path, stream) {
    const exactBodyFrom = { path, start: 100, end: 350 };
    try {
        const response = await fetch("https://api.example.test/part", { method: "PUT", exactBodyFrom }, stream);
        return "" + response.status;
    }
    catch (e) { return e.message; }
}
function progress() {
    const p = uploadProgress();
    return p ? p.loaded + "/" + p.total + Object.isFrozen(p) : "none";
}
export { send, progress, open };"#;
    let files = Arc::new(Files::new("progress"));
    let code = module(source, &[ORIGIN, FILES]);
    let mut app = IbexAppCarrier::from_plan(plan.finish().unwrap(), code, Default::default())
        .unwrap()
        .with_http_transport(files.clone())
        .unwrap();
    let mode = ExecutionMode::StatefulActor;
    let mut actor = IbexActorRuntime::new(Default::default(), 0, mode, []).unwrap();
    actor.enable_http();
    let start = |actor: &mut IbexActorRuntime, source: &str| {
        let args = Value::list(vec![Value::str("app:/tmp/clip")]).to_bytes();
        actor
            .start_local_call(&actor.instance(), &app, source, &args)
            .unwrap();
        actor.take_replies().pop().map(|(_, reply)| match reply {
            Reply::Called(Ok(bytes)) => Value::from_bytes(&bytes)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned(),
            other => panic!("{other:?}"),
        })
    };
    let none = Some("none".to_owned());
    assert_eq!(start(&mut actor, "progress"), none);
    assert_eq!(start(&mut actor, "send"), None);
    assert_eq!(start(&mut actor, "send"), None);
    // The host has not opened a file yet.
    assert_eq!(start(&mut actor, "progress"), none);
    let first = actor.take_fetch().unwrap().send(files.clone());
    assert_eq!(start(&mut actor, "progress"), Some("250/250true".into()));
    let second = actor.take_fetch().unwrap().send(files.clone());
    assert_eq!(start(&mut actor, "progress"), Some("500/500true".into()));
    actor.complete_fetch(first);
    assert_eq!(actor.take_replies().len(), 1);
    assert_eq!(start(&mut actor, "progress"), Some("250/250true".into()));
    actor.complete_fetch(second);
    assert_eq!(actor.take_replies().len(), 1);
    assert_eq!(start(&mut actor, "progress"), none);
    assert_eq!(files.sent()[0].1, bytes(100..350));
    assert_eq!(start(&mut actor, "open"), None);
    let request = actor.take_fetch().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        request.dispatch(files, Arc::default(), |reply| tx.send(reply).unwrap())
    });
    actor.complete_fetch(rx.recv_timeout(Duration::from_secs(10)).unwrap());
    let replies = actor.take_replies();
    assert_eq!(replies.len(), 1);
    assert_eq!(
        replies[0].1,
        Reply::Called(Ok(Value::str("200").to_bytes()))
    );
    assert_eq!(start(&mut actor, "progress"), none);
    actor.retire();
    worker.join().unwrap();
    // Outside the actor the module still loads, and an ordinary read may not send.
    let path = vec![Value::str("app:/tmp/clip")];
    let refused = call(&mut app, "read", "send", path);
    assert_eq!(refused, "capability denied");
}
