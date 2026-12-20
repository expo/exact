//! An app's `exact:http` import, bound under the `net.fetch` lines its bytecode carries and
//! sending only while an action's `send` runs its declared operation.
use exact_js_api::EngineConfig;
use exact_js_ibex::capsec_carriers::{HttpRequest, HttpResponse, HttpTransport};
use exact_js_ibex::IbexAppCarrier;
use exact_plan::asm::Asm;
use exact_plan::builder::PlanBuilder;
use exact_plan::{TypeKind, Value};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Recorded(Mutex<Vec<HttpRequest>>);

impl Recorded {
    fn lines(&self) -> Vec<String> {
        let seen = self.0.lock().unwrap();
        seen.iter()
            .map(|req| format!("{} {}", req.method.as_str(), req.url))
            .collect()
    }
}

/// Every byte value, so a lossy text conversion anywhere on the way changes it.
fn every_byte() -> Vec<u8> {
    (0..=255).collect()
}

impl HttpTransport for Recorded {
    fn resolve_ips(&self, _: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }
    fn send_hop(
        &self,
        req: &HttpRequest,
        _: IpAddr,
    ) -> Result<HttpResponse<Box<dyn std::io::Read>>, String> {
        self.0.lock().unwrap().push(req.clone());
        if !req.url.ends_with("/blob") {
            return Ok(HttpResponse {
                status: 200,
                headers: vec![("content-type".into(), "text/plain".into())],
                body: Box::new(std::io::Cursor::new(b"hello".to_vec())),
            });
        }
        let trace = req.headers.iter().find(|(n, _)| n == "x-trace");
        Ok(HttpResponse {
            status: 201,
            headers: vec![
                ("Content-Type".into(), "application/octet-stream".into()),
                (
                    "X-Echo".into(),
                    trace.map_or(String::new(), |(_, v)| v.clone()),
                ),
                ("x-echo".into(), "second".into()),
            ],
            body: Box::new(std::io::Cursor::new(every_byte())),
        })
    }
}

/// `label` is a resource read; `save` is the operation an action sends. A top-level request
/// runs on every evaluation of the module.
const SOURCE: &str = r#"import { fetch } from "exact:http";
let opened = "unsent";
try { opened = fetch("https://api.example.test/opened", "POST", "opened"); } catch (e) { opened = e.reason; }
function label() { return "label:" + opened; }
function save(url) {
    try { return fetch(url, "POST", "saved"); } catch (e) { return "refused:" + e.reason; }
}
function sneak(url) {
    try { return fetch(url); } catch (e) { return "refused:" + e.reason; }
}
function upload(url) {
    const bytes = new Uint8Array(4096);
    for (let i = 0; i < bytes.length; i++) bytes[i] = (i * 31) & 255;
    const headers = { Authorization: "Bearer t", "Content-Type": "application/octet-stream", "x-trace": "abc" };
    try {
        const r = fetch(url, { method: "PUT", headers, body: bytes });
        if (!Object.isFrozen(r) || !Object.isFrozen(r.headers)) return "mutable response";
        return [r.status, r.headers["content-type"], r.headers["x-echo"], new Uint8Array(r.body).join(",")].join("|");
    } catch (e) { return "refused:" + (e.reason || e.message); }
}
function parts(url) {
    const bytes = new Uint8Array([1, 128, 255, 4]);
    try {
        for (const body of [bytes.buffer, bytes.subarray(1, 3), new DataView(bytes.buffer, 2, 1), "é"]) {
            fetch(url, { method: "POST", body });
        }
        return "sent";
    } catch (e) { return e.message; }
}
function spoof(url) {
    for (const headers of [
        { "Content-Length": "5" }, { "Transfer-Encoding": "chunked" }, { Connection: "close" },
        { "Keep-Alive": "timeout=1" }, { TE: "trailers" }, { Trailer: "Digest" },
        { Upgrade: "h2c" }, { Expect: "100-continue" }, { "": "v" }, { "bad name": "v" },
        { x: "a\rb" }, { x: "a\nb" }, { x: "a\0b" }, { x: 1 }
    ]) {
        try { fetch(url, { headers }); return "sent " + JSON.stringify(headers); }
        catch (e) { if (!(e instanceof TypeError)) return "unexpected: " + e.message; }
    }
    try { return "" + fetch(url, { headers: { Host: "other.example.test" } }).status; }
    catch (e) { return "refused:" + (e.reason || e.message); }
}
export { label, save, sneak, upload, parts, spoof };"#;

fn carrier(grants: &[&str]) -> (IbexAppCarrier, Arc<Recorded>) {
    let mut b = PlanBuilder::new(0, 0);
    let text = b.primitive(TypeKind::String);
    b.source("label", &[], text);
    b.source("save", &[text], text);
    b.source("sneak", &[text], text);
    b.source("upload", &[text], text);
    b.source("parts", &[text], text);
    b.source("spoof", &[text], text);
    let maybe = b.option(text);
    let none = b.constant(&Value::Option(None));
    let url = b.str("https://api.example.test/items");
    // Each operation an action sends, with the mutation it sends to: `label` and `sneak`
    // are not among them.
    for (mutation, name) in [
        ("saved", "save"),
        ("uploaded", "upload"),
        ("sent", "parts"),
        ("spoofed", "spoof"),
    ] {
        let slot = b.slot(mutation, maybe, none);
        let target = b.mutation(mutation, slot, text);
        let source = b.str(name);
        let mut send = Asm::new();
        send.op(exact_plan::Opcode::Str, &[exact_plan::asm::Arg::Str(url)])
            .send(target, source, 1);
        let send = b.code(send);
        b.action(name, &[], &[], send);
    }
    let plan = b.finish().unwrap();
    let range = SOURCE.rfind("export {").unwrap()..SOURCE.len();
    let bindings = ["label", "save", "sneak", "upload", "parts", "spoof"]
        .map(|n| (n.to_owned(), n.to_owned()));
    let input = exact_js_ibex_compile::BundleInput::admit(SOURCE, range.clone(), &bindings)
        .unwrap()
        .with_http();
    let module =
        exact_js_ibex_compile::compile_bundle("app.bundle.mjs", &input, Some(range)).unwrap();
    let lines: Vec<String> = grants.iter().map(|g| g.to_string()).collect();
    let bytes = module.with_fetch_grants(&lines).bytes;
    let transport = Arc::new(Recorded::default());
    let carrier = IbexAppCarrier::from_plan(plan, bytes, EngineConfig::default())
        .unwrap()
        .with_http_transport(transport.clone())
        .unwrap();
    (carrier, transport)
}

/// A call the engine issued for `target`, the resource or mutation it answers.
fn issued(target: &str, source: &str, args: Vec<Value>) -> exact_engine_api::Call<()> {
    exact_engine_api::Call {
        capability: (),
        target: target.into(),
        source: source.into(),
        args: Value::list(args).to_bytes(),
    }
}

fn call(carrier: &mut IbexAppCarrier, target: &str, source: &str, args: Vec<Value>) -> String {
    let exact_engine_api::Reply::Called(Ok(reply)) = carrier.answer(&issued(target, source, args))
    else {
        panic!("{source} gave no value");
    };
    Value::from_bytes(&reply)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

/// Module evaluation and an export no action sends find the gate shut: zero requests, even
/// for a call issued for the sent mutation.
#[test]
fn loading_the_module_and_an_unrelated_export_send_nothing() {
    let (mut carrier, transport) = carrier(&["net.fetch https://api.example.test"]);
    assert_eq!(
        call(&mut carrier, "label", "label", vec![]),
        "label:outside_grant"
    );
    let url = Value::str("https://api.example.test/items");
    assert_eq!(
        call(&mut carrier, "saved", "sneak", vec![url]),
        "refused:outside_grant"
    );
    assert!(transport.lines().is_empty());
}

/// The operation an action sends makes exactly its own request, and only to a granted origin.
#[test]
fn the_declared_operation_sends_exactly_one_request() {
    let (mut carrier, transport) = carrier(&["net.fetch https://api.example.test"]);
    let granted = Value::str("https://api.example.test/items");
    assert_eq!(call(&mut carrier, "saved", "save", vec![granted]), "hello");
    let other = Value::str("https://other.example.test/items");
    assert_eq!(
        call(&mut carrier, "saved", "save", vec![other]),
        "refused:outside_grant"
    );
    assert_eq!(transport.lines(), ["POST https://api.example.test/items"]);
}

/// A local call opens its engine the same way, so its operation reaches the transport too.
#[test]
fn a_local_call_runs_the_declared_operation() {
    let (carrier, transport) = carrier(&["net.fetch https://api.example.test"]);
    let url = Value::str("https://api.example.test/items");
    let mut call = carrier.start_local_answer(&issued("saved", "save", vec![url]));
    let reply = call
        .take_reply()
        .expect("a synchronous call settles as it starts");
    let exact_engine_api::Reply::Called(Ok(bytes)) = reply else {
        panic!("{reply:?}");
    };
    assert_eq!(Value::from_bytes(&bytes).unwrap().as_str(), Some("hello"));
    assert_eq!(transport.lines().len(), 1);
}

/// Without `net.fetch` lines the module cannot load the capability, so no request goes out.
#[test]
fn a_module_without_fetch_grants_has_no_http_capability() {
    let (mut carrier, transport) = carrier(&[]);
    let args = Value::list(vec![Value::str("https://api.example.test/items")]).to_bytes();
    let err = carrier.invoke_bytes("save", &args).unwrap_err().to_string();
    assert!(err.contains("fetch"), "{err}");
    assert!(transport.lines().is_empty());
}

/// The options form sends its method, headers and binary body unchanged, and reads the
/// status, the response headers (by lowercase name) and a body that is not valid UTF-8.
#[test]
fn the_options_form_carries_headers_and_bytes_both_ways() {
    let (mut carrier, transport) = carrier(&["net.fetch https://api.example.test"]);
    let url = Value::str("https://api.example.test/blob");
    let every: Vec<String> = every_byte().iter().map(u8::to_string).collect();
    assert_eq!(
        call(&mut carrier, "uploaded", "upload", vec![url]),
        format!(
            "201|application/octet-stream|abc, second|{}",
            every.join(",")
        )
    );
    let seen = transport.0.lock().unwrap();
    let [req] = seen.as_slice() else {
        panic!("{} requests", seen.len());
    };
    assert_eq!(req.method.as_str(), "PUT");
    let headers = [
        ("Authorization", "Bearer t"),
        ("Content-Type", "application/octet-stream"),
        ("x-trace", "abc"),
    ]
    .map(|(n, v)| (n.to_owned(), v.to_owned()));
    assert_eq!(req.headers, headers);
    let sent: Vec<u8> = (0..4096u32).map(|i| (i * 31) as u8).collect();
    assert_eq!(req.body, sent);
}

#[test]
fn a_view_sends_only_the_selected_bytes() {
    let (mut carrier, transport) = carrier(&["net.fetch https://api.example.test"]);
    let url = Value::str("https://api.example.test/items");
    assert_eq!(call(&mut carrier, "sent", "parts", vec![url]), "sent");
    let seen = transport.0.lock().unwrap();
    let bodies: Vec<_> = seen.iter().map(|req| req.body.as_slice()).collect();
    assert_eq!(
        bodies,
        [&[1, 128, 255, 4][..], &[128, 255], &[255], "é".as_bytes()]
    );
}

/// A header the transport owns is refused before any request leaves, as is an origin
/// outside the grants in the options form.
#[test]
fn a_transport_header_and_an_ungranted_origin_send_nothing() {
    let (mut carrier, transport) = carrier(&["net.fetch https://api.example.test"]);
    let url = Value::str("https://api.example.test/items");
    let refused = call(&mut carrier, "spoofed", "spoof", vec![url]);
    assert!(
        refused.starts_with("refused:") && refused.contains("host"),
        "{refused}"
    );
    let other = Value::str("https://other.example.test/blob");
    assert_eq!(
        call(&mut carrier, "uploaded", "upload", vec![other]),
        "refused:outside_grant"
    );
    assert!(transport.lines().is_empty());
}
