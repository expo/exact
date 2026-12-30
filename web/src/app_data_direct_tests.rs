//! Web direct-function, shared-table, safety, recovery, and compiler tests (LLP 1279 D1, D4).
use super::*;

#[test]
fn web_direct_functions_run_survive_memory_grow_and_refuse_mismatched_wasm_on_open() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("direct-web");
    let contract = r#"type Order = { price: number, quantity: number, active: bool, name: string }
type Summary = { total: number, matched: number }
component App:
  state cart: Order[] = [
    Order(price=12.5, quantity=2, active=true, name="coffee"),
    Order(price=18.0, quantity=3, active=true, name="beans"),
  ]
  resource summary = scoreCatalog(10) as shape Summary
  resource total = sumScreen(cart, 10) as shape number
  view:
    text `${summary.total} ${total}`
"#;
    let app_rs = r#"use exact_app::{Answering, App, Error, Rows, Table, Value};
use exact_types::{Order, Summary};
use std::rc::Rc;

struct Orders;
exact_app::export!(Orders: sumScreen; best, boom, checkBool);

impl App for Orders {
    fn open(_: bool) -> Self { Orders }
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, tables: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("sumScreen", [Value::Number(min_price)]) => {
                    let table = tables.first().ok_or_else(|| Error::code("E_TABLE", "missing"))?;
                    let sum = table.rows::<Order, _>(|rows| {
                        rows.iter()
                            .filter(|r| r.active() && r.price() >= *min_price)
                            .map(|r| r.price() * r.quantity())
                            .sum::<f64>()
                    })?;
                    Ok(Value::Number(sum))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}

fn best(orders: Rows<'_, Order>, min_price: f64) -> Summary {
    let (mut total, mut matched) = (0.0, 0.0);
    for row in orders {
        if row.active() && row.price() >= min_price {
            total += row.price() * row.quantity();
            matched += 1.0;
        }
    }
    Summary { total, matched }
}

fn boom() -> f64 {
    panic!("simulated wasm panic");
}

fn checkBool(flag: bool) -> bool {
    flag
}
"#;
    let app_ts = r#"import { best, boom, checkBool } from "exact:app";
import { table } from "exact:table";

const catalog = table.Order([
  { price: 12.5, quantity: 2, active: true, name: "coffee" },
  { price: 4.0, quantity: 5, active: true, name: "tea" },
  { price: 18.0, quantity: 3, active: true, name: "beans" },
]);

export function scoreCatalog(minPrice: number) {
  return checkBool(true) ? best(catalog, minPrice) : { total: boom(), matched: 0 };
}
"#;
    write_app(&app, SIMPLE_MANIFEST, contract, Some(app_rs), Some(app_ts));
    let out = temp.path().join("out");
    let built = crate::build(&Build {
        app,
        out: out.clone(),
        development: true,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");

    let assets = out.join("assets");
    let find = |prefix: &str, suffix: &str| {
        fs::read_dir(&assets)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                let n = p.file_name().unwrap().to_str().unwrap();
                n.starts_with(prefix) && n.ends_with(suffix)
            })
            .unwrap()
    };
    let wasm = find("app.", ".wasm");
    let direct_rt = find("exact-direct-rt.", ".mjs");
    let direct_entry = find("exact-direct.", ".mjs");

    let script = format!(
        r#"
import {{ readFileSync }} from 'node:fs';
import {{ pathToFileURL }} from 'node:url';
const wasmBytes = readFileSync({wasm_path});
globalThis.fetch = async () => new Response(wasmBytes, {{ status: 200, headers: {{ 'Content-Type': 'application/wasm' }} }});
const {{ openDirect }} = await import(pathToFileURL({direct_rt_path}).href);
const direct = await import(pathToFileURL({direct_path}).href);
const t = direct.table.Order([
  {{ price: 12.5, quantity: 2, active: true, name: 'coffee' }},
  {{ price: 18.0, quantity: 3, active: true, name: 'beans' }},
]);
// 2.1: length & get on Web table handles.
if (t.length !== 2) throw new Error('bad length: ' + t.length);
const r0 = t.get(0);
if (r0.price !== 12.5 || r0.quantity !== 2 || r0.active !== true || r0.name !== 'coffee') {{
  throw new Error('bad row 0: ' + JSON.stringify(r0));
}}
let oob = false;
try {{ t.get(2); }} catch (e) {{ oob = e instanceof RangeError; }}
if (!oob) throw new Error('expected RangeError on out-of-bounds get');

const first = direct.best(t, 10);
if (first.total !== 79 || first.matched !== 2) throw new Error('unexpected first: ' + JSON.stringify(first));

// 2.7: finite number, strict bool, exact arity.
let badNum = false;
try {{ direct.best(t, Number.NaN); }} catch (e) {{ badNum = /finite/.test(e.message); }}
let badBool = false;
try {{ direct.checkBool('hi'); }} catch (e) {{ badBool = /boolean/.test(e.message); }}
let badArity = false;
try {{ direct.best(t, 10, 999); }} catch (e) {{ badArity = /expects 2 arguments, got 3/.test(e.message); }}
if (!badNum || !badBool || !badArity) throw new Error('validation failed: ' + [badNum, badBool, badArity]);

// 5.1: panic traps Wasm, then next call re-opens while pre-trap handle says to make it again.
let trapped = false;
try {{ direct.boom(); }} catch (e) {{ trapped = /trapped/.test(e.message); }}
let staleCall = '';
try {{ direct.best(t, 10); }} catch (e) {{ staleCall = e.message; }}
let staleGet = '';
try {{ t.get(0); }} catch (e) {{ staleGet = e.message; }}
const tFresh = direct.table.Order([{{ price: 12.5, quantity: 2, active: true, name: 'coffee' }}]);
const afterTrap = direct.best(tFresh, 10);
if (!trapped || !staleCall.includes('make the table again') || !staleGet.includes('make the table again') || afterTrap.total !== 25) {{
  throw new Error('trap recovery failed: ' + JSON.stringify({{ trapped, staleCall, staleGet, afterTrap }}));
}}

const mod = new WebAssembly.Module(wasmBytes);
const d = openDirect(mod, []);
const bestInfo = d.exports.find((e) => e.function && e.name === 'best');
d.close();

let missingErr = '';
try {{ openDirect(mod, [['absent', bestInfo.digest]]); }} catch (e) {{ missingErr = e.message; }}
if (missingErr !== 'app.ts imports direct function `absent`, which app.rs does not offer.') {{
  throw new Error('wrong missing sentence: ' + missingErr);
}}

let mismatchErr = '';
try {{ openDirect(mod, [['best', 'wrong-digest']]); }} catch (e) {{ mismatchErr = e.message; }}
if (mismatchErr !== 'app.ts imports direct function `best` with other types than app.rs offers.') {{
  throw new Error('wrong mismatch sentence: ' + mismatchErr);
}}

// 1.2 & 1.3: single-pass getter snapshot + WeakMap handle isolation (no cross-instance / Proxy leak).
const d2 = openDirect(mod, [['best', bestInfo.digest]]);
const d3 = openDirect(mod, [['best', bestInfo.digest]]);
const directSrc = readFileSync({direct_path}, 'utf8');
const m = directSrc.match(/makeTable\((\d+),(\d+),(\d+),(\d+),(\[[^\]]+(?:\],\[[^\]]+)*\]\])/);
const cols = JSON.parse(m[5].replace(/'/g, '"'));
let reads = 0;
const trickyRow = {{
  price: 12.5, quantity: 2, active: true,
  get name() {{ reads++; d2.memory.grow(1); return reads === 1 ? 'ok' : '\u00ff\u00ff\u00ff'; }},
}};
const t2 = d2.makeTable(Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4]), cols, [trickyRow]);
if (reads !== 1 || t2.get(0).name !== 'ok') throw new Error('expected single-pass getter read, got ' + reads);
const bound = d2.bind('best', [['T', Number(m[1]), Number(m[2])], ['N']], {{ size: 16, fields: [['total', 'N', 0], ['matched', 'N', 8]] }});
const bound3 = d3.bind('best', [['T', Number(m[1]), Number(m[2])], ['N']], {{ size: 16, fields: [['total', 'N', 0], ['matched', 'N', 8]] }});
let crossErr = false;
try {{ bound3(t2, 10); }} catch (e) {{ crossErr = /live table handle/.test(e.message); }}
let proxySaw = 0;
const spy = new Proxy({{}}, {{ get(_t, _k) {{ proxySaw++; return undefined; }} }});
let proxyErr = false;
try {{ bound(spy, 10); }} catch (e) {{ proxyErr = /live table handle/.test(e.message); }}
if (!crossErr || !proxyErr || proxySaw !== 0) throw new Error('handle isolation failed: ' + [crossErr, proxyErr, proxySaw]);

// Grow Wasm memory to detach old ArrayBuffer and verify calls still succeed.
const oldBuf = d2.memory.buffer;
d2.memory.grow(4);
if (oldBuf.byteLength !== 0) throw new Error('expected old buffer to detach on memory.grow');
const after = bound(t2, 10);
if (after.total !== 25 || after.matched !== 1) throw new Error('unexpected after grow: ' + JSON.stringify(after));
d2.close();
d3.close();
console.log('WEB_DIRECT_OK');
"#,
        wasm_path = serde_json::to_string(&wasm.to_string_lossy().as_ref()).unwrap(),
        direct_rt_path = serde_json::to_string(&direct_rt.to_string_lossy().as_ref()).unwrap(),
        direct_path = serde_json::to_string(&direct_entry.to_string_lossy().as_ref()).unwrap(),
    );
    let output = crate::tests::run_js(&script);
    assert_eq!(String::from_utf8_lossy(&output).trim(), "WEB_DIRECT_OK");
}

#[test]
fn web_direct_refusals_and_account_factory() {
    let contract = r#"
type Order = { price: number }
component App:
  resource n = score() as shape number
  view:
    text `${n}`
"#;
    let rs_no_direct = r#"use exact_app::{Answering, App, Error, Table, Value};
use std::rc::Rc;
struct S;
exact_app::export!(S: other);
impl App for S {
    fn open(_: bool) -> Self { S }
    fn call(self: Rc<Self>, s: &str, _: Vec<Value>, _: Vec<Table>) -> Answering {
        Box::pin(async move { Err(Error::code("E", s)) })
    }
}
"#;
    let rs_with_direct = r#"use exact_app::Rows;
use exact_types::Order;
exact_app::export!(direct: sum);
fn sum(rows: Rows<'_, Order>) -> f64 { rows.iter().map(|r| r.price()).sum() }
"#;

    // 2.7: exact:table without direct functions refused with exact shared sentence.
    let t1 = tempfile::tempdir().unwrap();
    let app1 = t1.path().join("app");
    write_app(
        &app1,
        SIMPLE_MANIFEST,
        contract,
        Some(rs_no_direct),
        Some("import { table } from \"exact:table\";\nexport function score() { return table.Order([]).length; }\n"),
    );
    let built = crate::build(&Build {
        app: app1,
        out: t1.path().join("out"),
        development: true,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(
        msg.contains(exact_js_api::direct::NO_DIRECT_TABLE_REFUSAL),
        "{msg}"
    );

    // 6.4: top-level side effect inside table.Order(evil()) refused.
    let t2 = tempfile::tempdir().unwrap();
    let app2 = t2.path().join("app");
    write_app(
        &app2,
        SIMPLE_MANIFEST,
        contract,
        Some(rs_with_direct),
        Some("import { sum } from \"exact:app\";\nimport { table } from \"exact:table\";\nfunction evil() { return []; }\nconst bad = table.Order(evil());\nexport function score() { return sum(bad); }\n"),
    );
    let built = crate::build(&Build {
        app: app2,
        out: t2.path().join("out"),
        development: true,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(msg.contains("top-level"), "{msg}");

    // 6.4: build-time route reading ts_source importing exact:app refused.
    let t3 = tempfile::tempdir().unwrap();
    let app3 = t3.path().join("app");
    let build_route_contract = r#"
type Order = { price: number }
routes nav:
  home "/" render=build
component App:
  resource n = score() as shape number
  view:
    text `${n}`
"#;
    write_app(
        &app3,
        SIMPLE_MANIFEST,
        build_route_contract,
        Some(rs_with_direct),
        Some("import { sum } from \"exact:app\";\nimport { table } from \"exact:table\";\nexport function score() { return sum(table.Order([{ price: 1 }])); }\n"),
    );
    let built = crate::build(&Build {
        app: app3,
        out: t3.path().join("out"),
        development: true,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Findings, "{built:?}");
    let msg = first_message(&built.findings);
    assert!(msg.contains("build time"), "{msg}");

    // 6.4: account-guarded app (factory_esm) importing exact:app + exact:table builds cleanly.
    let t4 = tempfile::tempdir().unwrap();
    let app4 = t4.path().join("app");
    let account = include_str!("../tests/auth-cookie/app.contract");
    let declare = "component Notebook:\n";
    let account_contract = format!(
        "type Order = {{ price: number }}\n{}",
        account.replacen(
            declare,
            "component Notebook:\n  resource score = score() as shape number\n",
            1,
        )
    );
    let account_manifest = include_str!("../tests/auth-cookie/app.json");
    write_app(
        &app4,
        account_manifest,
        &account_contract,
        Some(rs_with_direct),
        Some("import { sum } from \"exact:app\";\nimport { table } from \"exact:table\";\nexport function score(): number { return sum(table.Order([{ price: 9 }])); }\n"),
    );
    let out4 = t4.path().join("out");
    let built = crate::build(&Build {
        app: app4,
        out: out4.clone(),
        development: true,
        fragment: None,
    });
    assert_eq!(built.verdict, Verdict::Pass, "{built:?}");
    let app_mjs = fs::read_dir(out4.join("assets"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            let n = p.file_name().unwrap().to_str().unwrap();
            n.starts_with("app.") && n.ends_with(".mjs")
        })
        .unwrap();
    let app_js = fs::read_to_string(&app_mjs).unwrap();
    assert!(
        app_js.starts_with("import * as __exactDirect from \"./exact-direct."),
        "{app_js}"
    );
}
