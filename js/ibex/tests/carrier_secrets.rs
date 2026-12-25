//! An app's `exact:secrets` import, bound under the `secret.keep` lines its bytecode carries:
//! reads only while an export runs, changes only in an action's `send`, and stale changes
//! refused (LLP 1172.009.000 D1–D3).
use exact_engine_api::{reply_authority::ReplyEpoch, Call, CapabilityInfo, Reply};
use exact_js_api::EngineConfig;
use exact_js_ibex::capsec_secrets::SecretStore;
use exact_js_ibex::IbexAppCarrier;
use exact_plan::asm::Asm;
use exact_plan::builder::PlanBuilder;
use exact_plan::{TypeKind, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A store that counts its operations and can be changed by another writer.
#[derive(Default)]
struct Store {
    items: Mutex<BTreeMap<String, String>>,
    operations: Mutex<usize>,
    /// Set the item to this before the next write, as another session would.
    racer: Mutex<Option<String>>,
    unavailable: Mutex<bool>,
}

impl Store {
    fn operation(&self) -> Result<(), String> {
        *self.operations.lock().unwrap() += 1;
        if *self.unavailable.lock().unwrap() {
            return Err("secret EUNAVAILABLE_LOCKED: before first unlock".into());
        }
        Ok(())
    }
}

impl SecretStore for Store {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        self.operation()?;
        Ok(self.items.lock().unwrap().get(name).cloned())
    }

    fn write(
        &self,
        name: &str,
        seen: Option<Option<&str>>,
        value: Option<&str>,
    ) -> Result<bool, String> {
        self.operation()?;
        let mut items = self.items.lock().unwrap();
        if let Some(raced) = self.racer.lock().unwrap().take() {
            items.insert(name.into(), raced);
        }
        if seen.is_some_and(|seen| seen != items.get(name).map(String::as_str)) {
            return Ok(false);
        }
        match value {
            Some(value) => items.insert(name.into(), value.into()),
            None => items.remove(name),
        };
        Ok(true)
    }
}

/// `count` is a resource; `add`, `clear`, `huge`, `other` and `guarded` are operations an
/// action sends; `sneak` is not. A top-level read runs while the module loads.
const SOURCE: &str = r#"import { read, write, remove } from "exact:secrets";
function why(e) { return e.code === "CAP_DENIED" ? "denied" : (e.code || e.message); }
let loaded = "unread";
read("totp.entries").then(v => { loaded = "read:" + v; }, e => { loaded = why(e); });
async function count() {
    const v = await read("totp.entries");
    return loaded + "|" + (v === null ? "none" : String(JSON.parse(v).length));
}
async function add(entry) {
    try {
        const v = await read("totp.entries");
        const list = v === null ? [] : JSON.parse(v);
        list.push(entry);
        await write("totp.entries", JSON.stringify(list));
        return "added:" + list.length;
    } catch (e) { return why(e); }
}
async function clear() {
    try { await remove("totp.entries"); return "cleared"; } catch (e) { return why(e); }
}
async function huge() {
    try { await write("totp.entries", "é".repeat(32769)); return "written"; } catch (e) { return why(e); }
}
async function other() {
    try { await read("session"); return "read"; } catch (e) { return why(e); }
}
async function guarded() {
    try { await read("vault.key"); return "read"; } catch (e) { return why(e); }
}
async function sneak() {
    try { await write("totp.entries", "[]"); return "written"; } catch (e) { return why(e); }
}
export { count, add, clear, huge, other, guarded, sneak };"#;

const EXPORTS: [&str; 7] = ["count", "add", "clear", "huge", "other", "guarded", "sneak"];

fn module(lines: &[&str]) -> (exact_plan::Plan, Vec<u8>) {
    let mut b = PlanBuilder::new(0, 0);
    let text = b.primitive(TypeKind::String);
    for name in EXPORTS {
        let args: &[_] = if name == "add" { &[text] } else { &[] };
        b.source(name, args, text);
    }
    let maybe = b.option(text);
    let none = b.constant(&Value::Option(None));
    let entry = b.str("entry");
    for name in ["add", "clear", "huge", "other", "guarded"] {
        let slot = b.slot(name, maybe, none);
        let target = b.mutation(name, slot, text);
        let source = b.str(name);
        let mut send = Asm::new();
        let arity = if name == "add" {
            send.op(exact_plan::Opcode::Str, &[exact_plan::asm::Arg::Str(entry)]);
            1
        } else {
            0
        };
        send.send(target, source, arity);
        let send = b.code(send);
        b.action(name, &[], &[], send);
    }
    let plan = b.finish().unwrap();
    let range = SOURCE.rfind("export {").unwrap()..SOURCE.len();
    let bindings = EXPORTS.map(|n| (n.to_owned(), n.to_owned()));
    let input = exact_js_ibex_compile::BundleInput::admit(SOURCE, range.clone(), &bindings)
        .unwrap()
        .with_secrets();
    let module =
        exact_js_ibex_compile::compile_bundle("app.bundle.mjs", &input, Some(range)).unwrap();
    let lines: Vec<String> = lines.iter().map(|g| g.to_string()).collect();
    (plan, module.with_secret_grants(&lines).bytes)
}

fn carrier() -> (IbexAppCarrier, Arc<Store>) {
    let (plan, bytes) = module(&[
        "secret.keep totp.entries",
        "secret.keep vault.key user-presence",
    ]);
    let store = Arc::new(Store::default());
    let carrier = IbexAppCarrier::from_plan(plan, bytes, EngineConfig::default())
        .unwrap()
        .with_secret_store(store.clone())
        .unwrap();
    (carrier, store)
}

fn issued(target: &str, source: &str, args: Vec<Value>) -> Call<CapabilityInfo> {
    Call {
        capability: ReplyEpoch::default().issue_for_owner(1, 2, 3).0,
        target: target.into(),
        source: source.into(),
        args: Value::list(args).to_bytes(),
    }
}

fn call(carrier: &mut IbexAppCarrier, target: &str, source: &str, args: Vec<Value>) -> String {
    let call = issued(target, source, args);
    let Reply::Called(Ok(reply)) = carrier.answer(&call, call.capability.kind()) else {
        panic!("{source} gave no value");
    };
    Value::from_bytes(&reply)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

fn send(carrier: &mut IbexAppCarrier, source: &str) -> String {
    let args = if source == "add" {
        vec![Value::str("entry")]
    } else {
        Vec::new()
    };
    call(carrier, source, source, args)
}

#[test]
fn module_evaluation_reads_nothing_and_a_send_changes_the_store() {
    let (mut carrier, store) = carrier();
    assert_eq!(call(&mut carrier, "count", "count", vec![]), "denied|none");
    assert_eq!(send(&mut carrier, "add"), "added:1");
    assert_eq!(send(&mut carrier, "add"), "added:2");
    assert_eq!(call(&mut carrier, "count", "count", vec![]), "denied|2");
    assert_eq!(
        store.items.lock().unwrap()["totp.entries"],
        r#"["entry","entry"]"#
    );
    assert_eq!(send(&mut carrier, "clear"), "cleared");
    assert_eq!(call(&mut carrier, "count", "count", vec![]), "denied|none");
}

#[test]
fn an_export_no_action_sends_changes_nothing() {
    let (mut carrier, store) = carrier();
    assert_eq!(call(&mut carrier, "count", "sneak", vec![]), "denied");
    assert_eq!(call(&mut carrier, "add", "sneak", vec![]), "denied");
    assert_eq!(send(&mut carrier, "add"), "added:1");
    let before = *store.operations.lock().unwrap();
    assert_eq!(
        call(&mut carrier, "count", "add", vec![Value::str("x")]),
        "denied"
    );
    assert_eq!(
        *store.operations.lock().unwrap(),
        before + 1,
        "only the read reached the store"
    );
    assert_eq!(store.items.lock().unwrap()["totp.entries"], r#"["entry"]"#);
}

#[test]
fn undeclared_protected_and_oversized_calls_never_reach_the_store() {
    let (mut carrier, store) = carrier();
    assert_eq!(send(&mut carrier, "other"), "denied");
    assert_eq!(send(&mut carrier, "guarded"), "PresenceRequired");
    assert_eq!(send(&mut carrier, "huge"), "TooLarge");
    assert_eq!(*store.operations.lock().unwrap(), 0);
}

#[test]
fn a_change_after_the_read_is_refused_and_kept() {
    let (mut carrier, store) = carrier();
    assert_eq!(send(&mut carrier, "add"), "added:1");
    *store.racer.lock().unwrap() = Some("[1,2,3]".into());
    assert_eq!(send(&mut carrier, "add"), "ECHANGED");
    assert_eq!(store.items.lock().unwrap()["totp.entries"], "[1,2,3]");
    assert_eq!(send(&mut carrier, "add"), "added:4");
}

#[test]
fn an_unavailable_store_rejects_without_a_value() {
    let (mut carrier, store) = carrier();
    assert_eq!(send(&mut carrier, "add"), "added:1");
    *store.unavailable.lock().unwrap() = true;
    assert_eq!(send(&mut carrier, "add"), "SecretUnavailable");
    *store.unavailable.lock().unwrap() = false;
    assert_eq!(call(&mut carrier, "count", "count", vec![]), "denied|1");
}

#[test]
fn a_host_without_a_store_refuses_the_module() {
    let (plan, bytes) = module(&["secret.keep totp.entries"]);
    let mut carrier = IbexAppCarrier::from_plan(plan, bytes, EngineConfig::default()).unwrap();
    let call = issued("count", "count", vec![]);
    let Reply::Called(Err(failure)) = carrier.answer(&call, call.capability.kind()) else {
        panic!("the module loaded");
    };
    assert!(
        format!("{failure:?}").contains("cannot load `exact:secrets`"),
        "{failure:?}"
    );
}
