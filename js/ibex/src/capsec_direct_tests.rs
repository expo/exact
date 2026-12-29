use super::*;
use crate::IbexAppCarrier;
use exact_engine_api::Reply;
use exact_js_api::direct::{ReturnField, TableColumn};
use exact_js_api::EngineConfig;
use exact_js_ibex_compile::{compile_bundle, BundleInput};
use exact_library_carrier::Library;
use exact_plan::builder::PlanBuilder;
use exact_plan::Value;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

fn order_schema() -> TableSchema {
    TableSchema {
        name: "Order".into(),
        columns: vec![
            TableColumn {
                name: "price".into(),
                kind: TableScalar::Number,
                nullable: false,
            },
            TableColumn {
                name: "active".into(),
                kind: TableScalar::Bool,
                nullable: false,
            },
            TableColumn {
                name: "name".into(),
                kind: TableScalar::String,
                nullable: false,
            },
        ],
    }
}

fn best_spec() -> DirectFunction {
    DirectFunction {
        name: "best".into(),
        params: vec![
            DirectParam::Table(order_schema()),
            DirectParam::Number,
            DirectParam::Bool,
            DirectParam::String,
        ],
        ret: DirectReturn::Record {
            name: "Best".into(),
            fields: vec![
                ReturnField {
                    name: "total".into(),
                    kind: ReturnScalar::Number,
                },
                ReturnField {
                    name: "active".into(),
                    kind: ReturnScalar::Bool,
                },
            ],
        },
    }
}

fn fail_spec() -> DirectFunction {
    DirectFunction {
        name: "failCode".into(),
        params: vec![DirectParam::Number],
        ret: DirectReturn::Number,
    }
}

fn panic_spec() -> DirectFunction {
    DirectFunction {
        name: "willPanic".into(),
        params: vec![],
        ret: DirectReturn::Number,
    }
}

static SEEN_PTRS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static CALL_COUNT: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
struct BestResult {
    total: f64,
    active: u8,
}

// Minimal direct reader over IBSL v1 matching `exact_app::Rows`: header is 64 bytes,
// row stride is 24 bytes (price@0: f64, active@8: u32, name@12: (u32, u32)).
unsafe extern "C" fn direct_best(args: *const abi::DirectArg, out: *mut c_void) -> i32 {
    let view = (*args).view;
    let idx = CALL_COUNT.fetch_add(1, Ordering::Relaxed);
    if idx < SEEN_PTRS.len() {
        SEEN_PTRS[idx].store(view.bytes.data as usize, Ordering::Relaxed);
    }
    let min_price = (*args.add(1)).number;
    let only_active = (*args.add(2)).boolean != 0;
    let tag_bytes = (*args.add(3)).bytes;
    let tag = if tag_bytes.length == 0 {
        ""
    } else {
        let slice = core::slice::from_raw_parts(tag_bytes.data, tag_bytes.length);
        match core::str::from_utf8(slice) {
            Ok(s) => s,
            Err(_) => return -22,
        }
    };
    let bytes = core::slice::from_raw_parts(view.bytes.data, view.bytes.length);
    if bytes.len() < 64 || &bytes[0..4] != b"IBSL" {
        return -22;
    }
    let row_count = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
    let row_stride = u32::from_le_bytes(bytes[28..32].try_into().unwrap()) as usize;
    let rows_off = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    let pool_off = u32::from_le_bytes(bytes[44..48].try_into().unwrap()) as usize;
    let pool_len = u32::from_le_bytes(bytes[48..52].try_into().unwrap()) as usize;
    let pool = &bytes[pool_off..pool_off + pool_len];

    let mut total = 0.0f64;
    let mut any = false;
    for i in 0..row_count {
        let row = &bytes[rows_off + i * row_stride..rows_off + (i + 1) * row_stride];
        let price = f64::from_le_bytes(row[0..8].try_into().unwrap());
        let active = u32::from_le_bytes(row[8..12].try_into().unwrap()) != 0;
        let name_off = u32::from_le_bytes(row[12..16].try_into().unwrap()) as usize;
        let name_len = u32::from_le_bytes(row[16..20].try_into().unwrap()) as usize;
        let name = core::str::from_utf8_unchecked(&pool[name_off..name_off + name_len]);
        if (!only_active || active)
            && price >= min_price
            && (tag.is_empty() || name.starts_with(tag))
        {
            total += price;
            any = true;
        }
    }
    out.cast::<BestResult>().write(BestResult {
        total,
        active: u8::from(any),
    });
    0
}

unsafe extern "C" fn direct_fail(args: *const abi::DirectArg, _out: *mut c_void) -> i32 {
    (*args).number as i32
}

unsafe extern "C" fn direct_panic(_args: *const abi::DirectArg, _out: *mut c_void) -> i32 {
    match std::panic::catch_unwind(|| {
        panic!("simulated panic inside direct function");
    }) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

unsafe extern "C" fn noop_open(_: *const abi::Host) -> *mut c_void {
    core::ptr::null_mut()
}
unsafe extern "C" fn noop_turn(_: *mut c_void, _: *const abi::Batch, _: *mut abi::Batch) -> i32 {
    0
}
unsafe extern "C" fn noop_release(_: *mut c_void) {}
unsafe extern "C" fn noop_close(_: *mut c_void) {}

fn make_library(entries: Vec<(String, String, *const c_void)>) -> Library {
    let mut items = Vec::with_capacity(entries.len());
    let mut ptrs = Vec::with_capacity(entries.len());
    for (name, digest, func) in entries {
        items.push(Value::list(vec![
            Value::Number(f64::from(abi::export::FUNCTION)),
            Value::str(&name),
            Value::str(&digest),
        ]));
        ptrs.push(func);
    }
    let encoded = Value::list(items).to_bytes();
    let exports_bytes: &'static [u8] = Box::leak(encoded.into_boxed_slice());
    let fn_slice: &'static [*const c_void] = Box::leak(ptrs.into_boxed_slice());
    let table: &'static abi::Library = Box::leak(Box::new(abi::Library {
        version: abi::VERSION,
        size: core::mem::size_of::<abi::Library>() as u32,
        exports: abi::Bytes {
            data: exports_bytes.as_ptr(),
            length: exports_bytes.len(),
        },
        functions: if fn_slice.is_empty() {
            core::ptr::null()
        } else {
            fn_slice.as_ptr()
        },
        function_count: fn_slice.len(),
        open: noop_open,
        turn: noop_turn,
        release: noop_release,
        close: noop_close,
    }));
    // SAFETY: `table` is leaked `'static` valid library metadata for the unit test.
    unsafe { Library::new(table as *const abi::Library).unwrap() }
}

fn compile_direct_ibc(js: &str, trailer: &DirectTrailer) -> Vec<u8> {
    let export_clause = "export { run };";
    let full = format!("{js}\n{export_clause}");
    let start = full.len() - export_clause.len();
    let range = start..full.len();
    let bindings = vec![("run".to_owned(), "run".to_owned())];
    let mut input = BundleInput::admit(&full, range.clone(), &bindings).expect("admit");
    if !trailer.functions.is_empty() {
        input = input.with_direct_app();
    }
    if !trailer.tables.is_empty() {
        input = input.with_tables();
    }
    let compiled = compile_bundle("app.mjs", &input, Some(range)).expect("compile_bundle");
    compiled.with_direct_trailer(trailer).bytes
}

fn number_plan(source_name: &str) -> exact_plan::Plan {
    let mut b = PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    b.source(source_name, &[], num);
    b.finish().unwrap()
}

fn run_number_call(carrier: &mut IbexAppCarrier, source_name: &str) -> Result<f64, String> {
    let args = Value::list(vec![]).to_bytes();
    match carrier.reply(None, source_name, &args) {
        Reply::Called(Ok(bytes)) => match Value::from_bytes(&bytes).unwrap() {
            Value::Number(n) => Ok(n),
            other => Err(format!("expected Number, got {other:?}")),
        },
        Reply::Called(Err(fail)) => Err(fail.message),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[test]
fn direct_call_zero_copy_reads_table_and_returns_record() {
    let trailer = DirectTrailer {
        tables: vec![order_schema()],
        functions: vec![best_spec()],
    };
    let js = r#"
import { best } from "exact:app";
import { table } from "exact:table";
function run() {
const orders = table.Order([
    { price: 5, active: true, name: "apple" },
    { price: 15, active: true, name: "apricot" },
    { price: 25, active: false, name: "avocado" },
    { price: 30, active: true, name: "banana" },
]);
const r1 = best(orders, 10, true, "a");
const r2 = best(orders, 10, true, "a");
if (orders.length !== 4) throw new Error("bad length");
const row1 = orders.get(1);
if (row1.name !== "apricot" || row1.price !== 15 || row1.active !== true) {
    throw new Error("bad row1");
}
return r1.active && r2.active ? r1.total + r2.total : -1;
}
"#;
    let ibc = compile_direct_ibc(js, &trailer);
    let lib = make_library(vec![(
        "best".into(),
        best_spec().digest(),
        direct_best as *const c_void,
    )]);
    let plan = number_plan("run");
    CALL_COUNT.store(0, Ordering::Relaxed);
    SEEN_PTRS[0].store(0, Ordering::Relaxed);
    SEEN_PTRS[1].store(0, Ordering::Relaxed);
    let mut carrier = IbexAppCarrier::from_plan(plan, ibc, EngineConfig::default())
        .unwrap()
        .with_direct_libraries(vec![lib])
        .unwrap();
    let val = run_number_call(&mut carrier, "run").unwrap();
    assert_eq!(val, 30.0);
    // Both direct calls saw the exact same backing slab pointer: zero bytes copied.
    let p0 = SEEN_PTRS[0].load(Ordering::Relaxed);
    let p1 = SEEN_PTRS[1].load(Ordering::Relaxed);
    assert!(
        p0 != 0 && p0 == p1,
        "expected identical slab pointers, got {p0:#x} vs {p1:#x}"
    );
}

#[test]
fn lazy_table_unread_rows_allocate_no_js_objects_and_gc_drops_table() {
    let schema = order_schema();
    let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
    let ns = mint_table_binding(&mut vm, &[schema.clone()]).unwrap();
    let saved = vm.push_root(ns);
    let table_atom = vm.roots.atoms.intern("table");
    let v = vm.root_at(saved);
    let table_obj = get_prop_result(&mut vm, v, table_atom, None).unwrap();
    let r_table = vm.push_root(table_obj);
    let order_atom = vm.roots.atoms.intern("Order");
    let v = vm.root_at(r_table);
    let ctor = get_prop_result(&mut vm, v, order_atom, None).unwrap();
    let r_ctor = vm.push_root(ctor);

    // Build a 1,000-row JS array via a tiny module so we can pass it to `table.Order(rows)`.
    let bc = ibex_compile::compile_source(
        "export function make() { const out = []; for (let i = 0; i < 1000; i++) out.push({ price: i, active: i % 2 === 0, name: 'item-' + i }); return out; }",
        &ibex_compile::CompileOptions {
            filename: "make.js".into(),
            return_module_namespace: true,
            ..Default::default()
        },
    )
    .unwrap();
    let make_ns = vm.run_module(bc).unwrap();
    let r_make_ns = vm.push_root(make_ns);
    let make_atom = vm.roots.atoms.intern("make");
    let v = vm.root_at(r_make_ns);
    let make_fn = get_prop_result(&mut vm, v, make_atom, None).unwrap();
    let rows_js = vm.call_value(make_fn, JsValue::UNDEFINED, &[]).unwrap();
    vm.pop_roots(r_make_ns);

    let r_rows = vm.push_root(rows_js);
    let caps_before = vm.cap_live_count();
    let ctor_v = vm.root_at(r_ctor);
    let rows_v = vm.root_at(r_rows);
    let tbl = vm
        .call_value(ctor_v, JsValue::UNDEFINED, &[rows_v])
        .unwrap();
    // Release the input array and collect so only the Table object remains live.
    vm.pop_roots(r_rows);
    let r_tbl = vm.push_root(tbl);
    vm.collect_major().unwrap();
    let caps_with_table = vm.cap_live_count();
    assert_eq!(
        caps_with_table,
        caps_before + 1,
        "Table must hold exactly one host-data cap slot"
    );

    // Reading `length` and zero rows allocates zero row objects.
    let charged_before_get = vm.heap.charged_bytes();
    let len_atom = vm.roots.atoms.intern("length");
    let tbl_v = vm.root_at(r_tbl);
    let len_val = get_prop_result(&mut vm, tbl_v, len_atom, None).unwrap();
    assert_eq!(len_val.as_f64(), Some(1000.0));
    assert_eq!(vm.heap.charged_bytes(), charged_before_get);

    // Reading row 999 materializes only that single row.
    let get_atom = vm.roots.atoms.intern("get");
    let tbl_v = vm.root_at(r_tbl);
    let get_fn = get_prop_result(&mut vm, tbl_v, get_atom, None).unwrap();
    let tbl_v = vm.root_at(r_tbl);
    let row = vm
        .call_value(get_fn, tbl_v, &[JsValue::from_f64(999.0)])
        .unwrap();
    let r_row = vm.push_root(row);
    let charged_after_one = vm.heap.charged_bytes();
    let one_row_bytes = charged_after_one - charged_before_get;
    // One row is tiny (a few dozen bytes), far smaller than 1,000 materialized rows.
    assert!(one_row_bytes > 0 && one_row_bytes < 4096);
    let price_atom = vm.roots.atoms.intern("price");
    let row_v = vm.root_at(r_row);
    assert_eq!(
        get_prop_result(&mut vm, row_v, price_atom, None)
            .unwrap()
            .as_f64(),
        Some(999.0)
    );
    vm.pop_roots(r_row);

    // Dropping the last JS reference to the table lets GC reclaim its `TableHandle` slot.
    vm.pop_roots(r_tbl);
    vm.collect_major().unwrap();
    assert_eq!(
        vm.cap_live_count(),
        caps_before,
        "GC must drop TableHandle and release the underlying slab when unreachable"
    );
    vm.pop_roots(saved);
}

#[test]
fn nonzero_return_and_panic_become_js_exceptions() {
    let trailer = DirectTrailer {
        tables: vec![],
        functions: vec![fail_spec(), panic_spec()],
    };
    let js = r#"
import { failCode, willPanic } from "exact:app";
function run() {
let seen = 0;
try {
    failCode(42);
    return -1;
} catch (e) {
    seen += e.code;
}
try {
    willPanic();
    return -2;
} catch (e) {
    seen += (e.code === -1 ? 100 : 0);
}
return seen;
}
"#;
    let ibc = compile_direct_ibc(js, &trailer);
    let lib = make_library(vec![
        (
            "failCode".into(),
            fail_spec().digest(),
            direct_fail as *const c_void,
        ),
        (
            "willPanic".into(),
            panic_spec().digest(),
            direct_panic as *const c_void,
        ),
    ]);
    let mut carrier = IbexAppCarrier::from_plan(number_plan("run"), ibc, EngineConfig::default())
        .unwrap()
        .with_direct_libraries(vec![lib])
        .unwrap();
    assert_eq!(run_number_call(&mut carrier, "run").unwrap(), 142.0);
}

#[test]
fn open_check_refuses_missing_or_mismatched_direct_function_and_unbound_host() {
    let trailer = DirectTrailer {
        tables: vec![order_schema()],
        functions: vec![best_spec()],
    };
    let js = r#"
import { best } from "exact:app";
import { table } from "exact:table";
function run() {
return best(table.Order([]), 0, false, "").total;
}
"#;
    let ibc = compile_direct_ibc(js, &trailer);

    // Missing function refused on open.
    let empty_lib = make_library(vec![]);
    let err = check_direct_libraries(&ibc, &[empty_lib.clone()]).unwrap_err();
    assert!(
        err.contains("best") && err.contains("does not offer"),
        "{err}"
    );

    // Wrong digest (type mismatch) refused on open.
    let wrong_digest_lib = make_library(vec![(
        "best".into(),
        "0000000000000000000000000000000000000000000000000000000000000000".into(),
        direct_best as *const c_void,
    )]);
    let err = check_direct_libraries(&ibc, &[wrong_digest_lib.clone()]).unwrap_err();
    assert!(err.contains("best") && err.contains("other types"), "{err}");

    let err = IbexAppCarrier::from_plan(number_plan("run"), ibc.clone(), EngineConfig::default())
        .unwrap()
        .with_direct_libraries(vec![wrong_digest_lib])
        .err()
        .expect("mismatch must fail");
    assert!(err.contains("other types"), "{err}");

    // Running without binding direct libraries is refused.
    let mut unbound =
        IbexAppCarrier::from_plan(number_plan("run"), ibc, EngineConfig::default()).unwrap();
    let err = run_number_call(&mut unbound, "run").unwrap_err();
    assert!(err.contains("exact:app"), "{err}");
}

#[test]
#[ignore = "release microbenchmark for direct-call overhead and table creation"]
fn bench_direct_overhead() {
    use std::time::Instant;

    let order = TableSchema {
        name: "Order".into(),
        columns: vec![
            TableColumn {
                name: "price".into(),
                kind: TableScalar::Number,
                nullable: false,
            },
            TableColumn {
                name: "quantity".into(),
                kind: TableScalar::Number,
                nullable: false,
            },
            TableColumn {
                name: "active".into(),
                kind: TableScalar::Bool,
                nullable: false,
            },
            TableColumn {
                name: "name".into(),
                kind: TableScalar::String,
                nullable: false,
            },
        ],
    };
    let summary_best = DirectFunction {
        name: "best".into(),
        params: vec![DirectParam::Table(order.clone()), DirectParam::Number],
        ret: DirectReturn::Record {
            name: "Summary".into(),
            fields: vec![
                ReturnField {
                    name: "total".into(),
                    kind: ReturnScalar::Number,
                },
                ReturnField {
                    name: "matched".into(),
                    kind: ReturnScalar::Number,
                },
            ],
        },
    };

    #[repr(C)]
    struct SummaryOut {
        total: f64,
        matched: f64,
    }

    // Fallback matching DirectOrders/app.rs::best if EXACT_DIRECT_BENCH_DYLIB is unset.
    unsafe extern "C" fn fallback_best(args: *const abi::DirectArg, out: *mut c_void) -> i32 {
        let view = (*args).view;
        let min_price = (*args.add(1)).number;
        let bytes = core::slice::from_raw_parts(view.bytes.data, view.bytes.length);
        if bytes.len() < 64 || &bytes[0..4] != b"IBSL" {
            return -3;
        }
        let row_count = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
        let row_stride = u32::from_le_bytes(bytes[28..32].try_into().unwrap()) as usize;
        let rows_off = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
        let mut total = 0.0f64;
        let mut matched = 0.0f64;
        for i in 0..row_count {
            let row = &bytes[rows_off + i * row_stride..rows_off + (i + 1) * row_stride];
            let price = f64::from_le_bytes(row[0..8].try_into().unwrap());
            let quantity = f64::from_le_bytes(row[8..16].try_into().unwrap());
            let active = u32::from_le_bytes(row[16..20].try_into().unwrap()) != 0;
            if active && price >= min_price {
                total += price * quantity;
                matched += 1.0;
            }
        }
        out.cast::<SummaryOut>()
            .write(SummaryOut { total, matched });
        0
    }

    // Optionally load the real release-compiled DirectOrders AppCode.dylib via dlopen.
    let lib = if let Ok(path) = std::env::var("EXACT_DIRECT_BENCH_DYLIB") {
        let cpath = std::ffi::CString::new(path.as_str()).unwrap();
        // SAFETY: test-only dlopen of the freshly built DirectOrders release library.
        unsafe {
            let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
            assert!(!handle.is_null(), "dlopen failed for {path}");
            let sym = libc::dlsym(handle, c"exact_library_app".as_ptr());
            assert!(!sym.is_null(), "missing exact_library_app symbol");
            let entry: abi::Entry = core::mem::transmute(sym);
            let table = entry(&abi::Platform::NONE);
            Library::new(table).expect("Library::new from DirectOrders dylib")
        }
    } else {
        make_library(vec![(
            "best".into(),
            summary_best.digest(),
            fallback_best as *const c_void,
        )])
    };

    let digest = summary_best.digest();
    let raw_fn = lib
        .function("best", &digest)
        .expect("library must offer best with matching digest");
    // SAFETY: digest verified against `summary_best`.
    let fn_ptr: abi::DirectFn = unsafe { core::mem::transmute(raw_fn) };

    let trailer = DirectTrailer {
        tables: vec![order.clone()],
        functions: vec![summary_best.clone()],
    };
    let (app_mint, table_mint) = bind(&trailer, &[lib]).unwrap();
    let app_mint = app_mint.unwrap();
    let table_mint = table_mint.unwrap();

    let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
    let app_ns = app_mint(&mut vm, "bench").unwrap();
    let r_app = vm.push_root(app_ns);
    let tbl_ns = table_mint(&mut vm, "bench").unwrap();
    let r_tbl = vm.push_root(tbl_ns);

    // Expose `exact_best` and `exact_Order` on globalThis for tight-loop measurement.
    let global = vm.roots.intrinsics.global_obj;
    let best_atom = vm.roots.atoms.intern("best");
    let v = vm.root_at(r_app);
    let best_js = get_prop_result(&mut vm, v, best_atom, None).unwrap();
    let a_gb = vm.roots.atoms.intern("__best");
    put_own_prop_unchecked(&mut vm, global, a_gb, best_js).unwrap();

    let table_atom = vm.roots.atoms.intern("table");
    let v = vm.root_at(r_tbl);
    let table_obj = get_prop_result(&mut vm, v, table_atom, None).unwrap();
    let r_tobj = vm.push_root(table_obj);
    let order_atom = vm.roots.atoms.intern("Order");
    let v = vm.root_at(r_tobj);
    let order_ctor = get_prop_result(&mut vm, v, order_atom, None).unwrap();
    let a_go = vm.roots.atoms.intern("__Order");
    put_own_prop_unchecked(&mut vm, global, a_go, order_ctor).unwrap();

    let script = r#"
export function makeRows(n) {
const out = [];
for (let i = 0; i < n; i++) {
    out.push({
        price: (i % 50) + 1,
        quantity: (i % 4) + 1,
        active: (i % 2) === 0,
        name: "item-" + i,
    });
}
return out;
}
export function makeTable(rows) {
return __Order(rows);
}
export function loopDirect(tbl, iters) {
let acc = 0;
for (let i = 0; i < iters; i++) {
    const r = __best(tbl, 10);
    acc += r.total;
}
return acc;
}
export function loopEmpty(iters) {
let acc = 0;
for (let i = 0; i < iters; i++) {
    acc += 1;
}
return acc;
}
"#;
    let bc = ibex_compile::compile_source(
        script,
        &ibex_compile::CompileOptions {
            filename: "bench.js".into(),
            return_module_namespace: true,
            ..Default::default()
        },
    )
    .unwrap();
    let m_ns = vm.run_module(bc).unwrap();
    let r_m = vm.push_root(m_ns);
    let get_fn = |vm: &mut Vm, name: &str| {
        let a = vm.roots.atoms.intern(name);
        let ns = vm.root_at(r_m);
        get_prop_result(vm, ns, a, None).unwrap()
    };
    let fn_make_rows = get_fn(&mut vm, "makeRows");
    let r_mr = vm.push_root(fn_make_rows);
    let fn_make_table = get_fn(&mut vm, "makeTable");
    let r_mt = vm.push_root(fn_make_table);
    let fn_loop_direct = get_fn(&mut vm, "loopDirect");
    let r_ld = vm.push_root(fn_loop_direct);
    let fn_loop_empty = get_fn(&mut vm, "loopEmpty");
    let r_le = vm.push_root(fn_loop_empty);

    let median = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };

    // 1. Measure table.Order(4096 rows) creation time (21 runs).
    let f = vm.root_at(r_mr);
    let rows_4096 = vm
        .call_value(f, JsValue::UNDEFINED, &[JsValue::from_f64(4096.0)])
        .unwrap();
    let r_rows_4096 = vm.push_root(rows_4096);
    // Warmup
    let f = vm.root_at(r_mt);
    let arg = vm.root_at(r_rows_4096);
    let tbl_4096 = vm.call_value(f, JsValue::UNDEFINED, &[arg]).unwrap();
    let r_tbl_4096 = vm.push_root(tbl_4096);
    let mut make_us = Vec::new();
    for _ in 0..21 {
        let t0 = Instant::now();
        let f = vm.root_at(r_mt);
        let arg = vm.root_at(r_rows_4096);
        let _ = vm.call_value(f, JsValue::UNDEFINED, &[arg]).unwrap();
        make_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    vm.collect_major().unwrap();
    let make_4096_median_us = median(make_us.clone());

    // 2. Measure 1-row and 4,096-row direct call overhead beyond function alone.
    for &(row_count, iters) in &[(1usize, 50_000usize), (4096usize, 5_000usize)] {
        let f = vm.root_at(r_mr);
        let rows = vm
            .call_value(
                f,
                JsValue::UNDEFINED,
                &[JsValue::from_f64(row_count as f64)],
            )
            .unwrap();
        let r_rows = vm.push_root(rows);
        let f = vm.root_at(r_mt);
        let arg = vm.root_at(r_rows);
        let tbl = vm.call_value(f, JsValue::UNDEFINED, &[arg]).unwrap();
        let r_t = vm.push_root(tbl);

        // Grab the backing IBSL slice pointer to time Rust `best` alone on identical bytes.
        let slab_clone = {
            let tv = vm.root_at(r_t);
            let (handle, _) = vm.host_data::<TableHandle>(tv).unwrap();
            handle.slab.clone()
        };
        let slab_bytes = slab_clone.as_bytes();
        let raw_args = [
            abi::DirectArg {
                view: abi::View {
                    handle: 1,
                    bytes: abi::Bytes {
                        data: slab_bytes.as_ptr(),
                        length: slab_bytes.len(),
                    },
                },
            },
            abi::DirectArg { number: 10.0 },
        ];
        // Warmup both paths.
        let mut out = SummaryOut {
            total: 0.0,
            matched: 0.0,
        };
        for _ in 0..100 {
            // SAFETY: valid table view and output struct.
            let st = unsafe { (fn_ptr)(raw_args.as_ptr(), (&raw mut out).cast()) };
            assert_eq!(st, 0);
        }
        let f = vm.root_at(r_ld);
        let tv = vm.root_at(r_t);
        let _ = vm
            .call_value(f, JsValue::UNDEFINED, &[tv, JsValue::from_f64(100.0)])
            .unwrap();

        let mut alone_ns = Vec::new();
        let mut js_ns = Vec::new();
        let mut empty_ns = Vec::new();
        for _ in 0..9 {
            let t0 = Instant::now();
            let mut sink = 0.0f64;
            for _ in 0..iters {
                let st = unsafe { (fn_ptr)(raw_args.as_ptr(), (&raw mut out).cast()) };
                debug_assert_eq!(st, 0);
                sink += out.total;
            }
            std::hint::black_box(sink);
            alone_ns.push(t0.elapsed().as_secs_f64() * 1e9 / iters as f64);

            let t1 = Instant::now();
            let f = vm.root_at(r_ld);
            let tv = vm.root_at(r_t);
            let res = vm
                .call_value(
                    f,
                    JsValue::UNDEFINED,
                    &[tv, JsValue::from_f64(iters as f64)],
                )
                .unwrap();
            std::hint::black_box(res);
            js_ns.push(t1.elapsed().as_secs_f64() * 1e9 / iters as f64);

            let t2 = Instant::now();
            let f = vm.root_at(r_le);
            let res = vm
                .call_value(f, JsValue::UNDEFINED, &[JsValue::from_f64(iters as f64)])
                .unwrap();
            std::hint::black_box(res);
            empty_ns.push(t2.elapsed().as_secs_f64() * 1e9 / iters as f64);
        }

        let alone = median(alone_ns);
        let js_total = median(js_ns);
        let empty = median(empty_ns);
        let overhead_gross = js_total - alone;
        let overhead_net = js_total - alone - empty;
        println!(
            "BENCH rows={row_count} slab_bytes={} iters={iters}: alone={alone:.1}ns js_total={js_total:.1}ns js_loop={empty:.1}ns overhead_gross={overhead_gross:.1}ns overhead_net={overhead_net:.1}ns last_total={} last_matched={}",
            slab_bytes.len(),
            out.total,
            out.matched
        );
        vm.pop_roots(r_rows);
    }
    println!(
        "BENCH make_table_4096: median={make_4096_median_us:.1}us (min={:.1}us max={:.1}us)",
        make_us.iter().copied().fold(f64::INFINITY, f64::min),
        make_us.iter().copied().fold(0.0f64, f64::max),
    );
    vm.pop_roots(r_tbl_4096);
    vm.pop_roots(r_rows_4096);
    vm.pop_roots(r_le);
    vm.pop_roots(r_ld);
    vm.pop_roots(r_mt);
    vm.pop_roots(r_mr);
    vm.pop_roots(r_m);
    vm.pop_roots(r_tobj);
    vm.pop_roots(r_tbl);
    vm.pop_roots(r_app);
}
