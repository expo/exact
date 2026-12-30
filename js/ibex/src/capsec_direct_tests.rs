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

fn col(name: &str, kind: TableScalar) -> TableColumn {
    TableColumn {
        name: name.into(),
        kind,
        nullable: false,
        variants: Vec::new(),
    }
}

fn rfield(name: &str, kind: ReturnScalar) -> ReturnField {
    ReturnField {
        name: name.into(),
        kind,
    }
}

fn order_schema() -> TableSchema {
    TableSchema {
        name: "Order".into(),
        columns: vec![
            col("price", TableScalar::F64),
            col("active", TableScalar::Bool),
            col("name", TableScalar::Str),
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
                rfield("total", ReturnScalar::Number),
                rfield("active", ReturnScalar::Bool),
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
    let Ok(hdr) = exact_slab::Header::open(bytes, exact_slab::GOLDEN_ORDER_SCHEMA_ID, 24, false)
    else {
        return -22;
    };
    let pool = &bytes[hdr.pool_offset..hdr.pool_end];
    let mut total = 0.0f64;
    let mut any = false;
    for i in 0..hdr.row_count {
        let row = &bytes[hdr.rows_offset + i * 24..hdr.rows_offset + (i + 1) * 24];
        let price = exact_slab::read_f64(row, 0);
        let active = exact_slab::read_bool(row, 8);
        let (s, e) = exact_slab::read_str_range(row, 12).unwrap();
        let name = core::str::from_utf8_unchecked(&pool[s..e]);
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
    match std::panic::catch_unwind(|| panic!("simulated panic inside direct function")) {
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
    let exports_bytes: &'static [u8] = Box::leak(Value::list(items).to_bytes().into_boxed_slice());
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
    // SAFETY: `table` is leaked `'static` metadata for unit tests.
    unsafe { Library::new(table as *const abi::Library).unwrap() }
}

fn compile_direct_ibc(js: &str, trailer: &DirectTrailer) -> Vec<u8> {
    let export_clause = "export { run };";
    let full = format!("{js}\n{export_clause}");
    let range = (full.len() - export_clause.len())..full.len();
    let bindings = vec![("run".to_owned(), "run".to_owned())];
    let mut input = BundleInput::admit(&full, range.clone(), &bindings).expect("admit");
    if !trailer.functions.is_empty() {
        input = input.with_direct_app();
    }
    if !trailer.tables.is_empty() {
        input = input.with_tables();
    }
    compile_bundle("app.mjs", &input, Some(range))
        .expect("compile_bundle")
        .with_direct_trailer(trailer)
        .bytes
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

fn prop(vm: &mut Vm, obj: JsValue, name: &str) -> JsValue {
    let atom = vm.roots.atoms.intern(name);
    get_prop_result(vm, obj, atom, None).unwrap()
}

macro_rules! prop_h {
    ($scope:expr, $obj:expr, $name:expr) => {{
        let v = $scope.get($obj);
        prop($scope.vm(), v, $name)
    }};
}

macro_rules! call_h {
    ($scope:expr, $f:expr, $args:expr) => {{
        let fv = $scope.get($f);
        $scope
            .vm()
            .call_value(fv, JsValue::UNDEFINED, $args)
            .unwrap()
    }};
}

fn eval_module_fn(vm: &mut Vm, source: &str, name: &str) -> JsValue {
    let bc = ibex_compile::compile_source(
        source,
        &ibex_compile::CompileOptions {
            filename: "test.js".into(),
            return_module_namespace: true,
            ..Default::default()
        },
    )
    .unwrap();
    let ns = vm.run_module(bc).unwrap();
    let mut scope = vm.root_scope();
    let h = scope.root(ns);
    let live = scope.get(h);
    prop(scope.vm(), live, name)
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
    CALL_COUNT.store(0, Ordering::Relaxed);
    SEEN_PTRS[0].store(0, Ordering::Relaxed);
    SEEN_PTRS[1].store(0, Ordering::Relaxed);
    let mut carrier = IbexAppCarrier::from_plan(number_plan("run"), ibc, EngineConfig::default())
        .unwrap()
        .with_direct_libraries(vec![lib])
        .unwrap();
    assert_eq!(run_number_call(&mut carrier, "run").unwrap(), 30.0);
    let (p0, p1) = (
        SEEN_PTRS[0].load(Ordering::Relaxed),
        SEEN_PTRS[1].load(Ordering::Relaxed),
    );
    assert!(p0 != 0 && p0 == p1, "expected zero-copy slab pointer reuse");
}

#[test]
fn table_matches_golden_bytes_is_lazy_and_gc_drops_slab() {
    let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
    let mut scope = vm.root_scope();
    let ns = mint_table_binding(scope.vm(), &[order_schema()]).unwrap();
    let h_ns = scope.root(ns);
    let table_obj = prop_h!(scope, h_ns, "table");
    let h_table = scope.root(table_obj);
    let ctor = prop_h!(scope, h_table, "Order");
    let h_ctor = scope.root(ctor);

    // 1. Verify Ibex's table.Order emits the exact golden IBSL v1 bytes shared across the repo.
    let make_golden = eval_module_fn(
        scope.vm(),
        "export function g() { return [{ price: 12.5, active: true, name: 'hi' }, { price: 4, active: false, name: 'ok' }]; }",
        "g",
    );
    let golden_rows = scope
        .vm()
        .call_value(make_golden, JsValue::UNDEFINED, &[])
        .unwrap();
    let h_gr = scope.root(golden_rows);
    let gr = scope.get(h_gr);
    let golden_tbl = call_h!(scope, h_ctor, &[gr]);
    let (handle, _) = scope.vm().host_data::<TableHandle>(golden_tbl).unwrap();
    assert_eq!(handle.slab.as_bytes(), &exact_slab::GOLDEN_ORDER_BYTES);

    // 2. Build a 1,000-row table, confirm unread rows allocate no JS objects, and GC frees it.
    let make_1k = eval_module_fn(
        scope.vm(),
        "export function make() { const out = []; for (let i = 0; i < 1000; i++) out.push({ price: i, active: i % 2 === 0, name: 'item-' + i }); return out; }",
        "make",
    );
    let rows_1k = scope
        .vm()
        .call_value(make_1k, JsValue::UNDEFINED, &[])
        .unwrap();
    let h_1k = scope.root(rows_1k);
    scope.vm().collect_major().unwrap();
    let caps_before = scope.vm().cap_live_count();
    let r1k = scope.get(h_1k);
    let tbl = call_h!(scope, h_ctor, &[r1k]);
    let tbl_slot = scope.vm().push_root(tbl);
    scope.vm().collect_major().unwrap();
    assert_eq!(scope.vm().cap_live_count(), caps_before + 1);

    let charged_before = scope.vm().heap.charged_bytes();
    let tv = scope.vm().root_at(tbl_slot);
    assert_eq!(prop(scope.vm(), tv, "length").as_f64(), Some(1000.0));
    assert_eq!(scope.vm().heap.charged_bytes(), charged_before);

    let tv = scope.vm().root_at(tbl_slot);
    let get_fn = prop(scope.vm(), tv, "get");
    let tv = scope.vm().root_at(tbl_slot);
    let row = scope
        .vm()
        .call_value(get_fn, tv, &[JsValue::from_f64(999.0)])
        .unwrap();
    let h_row = scope.root(row);
    let one_row_bytes = scope.vm().heap.charged_bytes() - charged_before;
    assert!(one_row_bytes > 0 && one_row_bytes < 4096);
    assert_eq!(prop_h!(scope, h_row, "price").as_f64(), Some(999.0));

    scope.vm().pop_roots(tbl_slot);
    scope.vm().collect_major().unwrap();
    assert_eq!(scope.vm().cap_live_count(), caps_before);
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
try { failCode(42); return -1; } catch (e) { seen += e.code; }
try { willPanic(); return -2; } catch (e) { seen += (e.code === -1 ? 100 : 0); }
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
function run() { return best(table.Order([]), 0, false, "").total; }
"#;
    let ibc = compile_direct_ibc(js, &trailer);

    let err = check_direct_libraries(&ibc, &[make_library(vec![])]).unwrap_err();
    assert!(
        err.contains("best") && err.contains("does not offer"),
        "{err}"
    );

    let wrong = make_library(vec![(
        "best".into(),
        "0".repeat(64),
        direct_best as *const c_void,
    )]);
    let err = check_direct_libraries(&ibc, &[wrong.clone()]).unwrap_err();
    assert!(err.contains("best") && err.contains("other types"), "{err}");
    assert!(
        IbexAppCarrier::from_plan(number_plan("run"), ibc.clone(), EngineConfig::default())
            .unwrap()
            .with_direct_libraries(vec![wrong])
            .err()
            .unwrap()
            .contains("other types")
    );

    let mut unbound =
        IbexAppCarrier::from_plan(number_plan("run"), ibc, EngineConfig::default()).unwrap();
    assert!(run_number_call(&mut unbound, "run")
        .unwrap_err()
        .contains("exact:app"));
}

#[test]
#[ignore = "release microbenchmark for direct-call overhead and table creation"]
fn bench_direct_overhead() {
    use std::time::Instant;

    let order = TableSchema {
        name: "Order".into(),
        columns: vec![
            col("price", TableScalar::F64),
            col("quantity", TableScalar::F64),
            col("active", TableScalar::Bool),
            col("name", TableScalar::Str),
        ],
    };
    let summary_best = DirectFunction {
        name: "best".into(),
        params: vec![DirectParam::Table(order.clone()), DirectParam::Number],
        ret: DirectReturn::Record {
            name: "Summary".into(),
            fields: vec![
                rfield("total", ReturnScalar::Number),
                rfield("matched", ReturnScalar::Number),
            ],
        },
    };

    #[repr(C)]
    struct SummaryOut {
        total: f64,
        matched: f64,
    }

    unsafe extern "C" fn fallback_best(args: *const abi::DirectArg, out: *mut c_void) -> i32 {
        let view = (*args).view;
        let min_price = (*args.add(1)).number;
        let bytes = core::slice::from_raw_parts(view.bytes.data, view.bytes.length);
        let schema_id = exact_slab::compute_schema_id(
            4,
            [
                ("price", exact_slab::ColKind::F64 as u8, false),
                ("quantity", exact_slab::ColKind::F64 as u8, false),
                ("active", exact_slab::ColKind::Bool as u8, false),
                ("name", exact_slab::ColKind::Str as u8, false),
            ],
        );
        let Ok(hdr) = exact_slab::Header::open(bytes, schema_id, 32, false) else {
            return -3;
        };
        let (mut total, mut matched) = (0.0f64, 0.0f64);
        for i in 0..hdr.row_count {
            let row = &bytes[hdr.rows_offset + i * 32..hdr.rows_offset + (i + 1) * 32];
            let price = exact_slab::read_f64(row, 0);
            let quantity = exact_slab::read_f64(row, 8);
            if exact_slab::read_bool(row, 16) && price >= min_price {
                total += price * quantity;
                matched += 1.0;
            }
        }
        out.cast::<SummaryOut>()
            .write(SummaryOut { total, matched });
        0
    }

    let lib = if let Ok(path) = std::env::var("EXACT_DIRECT_BENCH_DYLIB") {
        let cpath = std::ffi::CString::new(path.as_str()).unwrap();
        unsafe {
            let handle = libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW);
            assert!(!handle.is_null(), "dlopen failed for {path}");
            let sym = [
                c"exact_library_rust",
                c"exact_library_c",
                c"exact_library_cpp",
                c"exact_library_zig",
                c"exact_library_laser",
                c"exact_library_blood",
            ]
            .into_iter()
            .find_map(|name| {
                let p = libc::dlsym(handle, name.as_ptr());
                (!p.is_null()).then_some(p)
            });
            let entry: abi::Entry = if let Some(sym) = sym {
                core::mem::transmute(sym)
            } else {
                #[repr(C)]
                struct AppLibs {
                    entries: *const abi::Entry,
                    count: usize,
                }
                let libs_sym = libc::dlsym(handle, c"exact_app_libraries".as_ptr());
                assert!(
                    !libs_sym.is_null(),
                    "missing exact_library_<lang> or exact_app_libraries"
                );
                let get_libs: extern "C" fn() -> *const AppLibs = core::mem::transmute(libs_sym);
                let libs = &*get_libs();
                assert!(libs.count > 0 && !libs.entries.is_null());
                *libs.entries
            };
            Library::new(entry(&abi::Platform::NONE)).expect("Library::new")
        }
    } else {
        make_library(vec![(
            "best".into(),
            summary_best.digest(),
            fallback_best as *const c_void,
        )])
    };

    let raw_fn = lib.function("best", &summary_best.digest()).unwrap();
    let fn_ptr: abi::DirectFn = unsafe { core::mem::transmute(raw_fn) };
    let trailer = DirectTrailer {
        tables: vec![order],
        functions: vec![summary_best],
    };
    let (Some(app_mint), Some(table_mint)) = bind(&trailer, &[lib]).unwrap() else {
        unreachable!();
    };

    let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
    let mut scope = vm.root_scope();
    let app_v = app_mint(scope.vm(), "bench").unwrap();
    let h_app = scope.root(app_v);
    let tbl_v = table_mint(scope.vm(), "bench").unwrap();
    let h_tbl = scope.root(tbl_v);
    let global = scope.vm().roots.intrinsics.global_obj;
    let best_js = prop_h!(scope, h_app, "best");
    let a_gb = scope.vm().roots.atoms.intern("__best");
    put_own_prop_unchecked(scope.vm(), global, a_gb, best_js).unwrap();
    let table_obj = prop_h!(scope, h_tbl, "table");
    let h_tobj = scope.root(table_obj);
    let order_ctor = prop_h!(scope, h_tobj, "Order");
    let a_go = scope.vm().roots.atoms.intern("__Order");
    put_own_prop_unchecked(scope.vm(), global, a_go, order_ctor).unwrap();

    let script = r#"
export function makeRows(n) {
  const out = [];
  for (let i = 0; i < n; i++) out.push({ price: (i % 50) + 1, quantity: (i % 4) + 1, active: (i % 2) === 0, name: "item-" + i });
  return out;
}
export function makeTable(rows) { return __Order(rows); }
export function loopDirect(tbl, iters) { let acc = 0; for (let i = 0; i < iters; i++) acc += __best(tbl, 10).total; return acc; }
export function loopEmpty(iters) { let acc = 0; for (let i = 0; i < iters; i++) acc += 1; return acc; }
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
    let m_v = scope.vm().run_module(bc).unwrap();
    let h_m = scope.root(m_v);
    let mr = prop_h!(scope, h_m, "makeRows");
    let h_mr = scope.root(mr);
    let mt = prop_h!(scope, h_m, "makeTable");
    let h_mt = scope.root(mt);
    let ld = prop_h!(scope, h_m, "loopDirect");
    let h_ld = scope.root(ld);
    let le = prop_h!(scope, h_m, "loopEmpty");
    let h_le = scope.root(le);
    let median = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };

    let rows_4096 = call_h!(scope, h_mr, &[JsValue::from_f64(4096.0)]);
    let h_r4096 = scope.root(rows_4096);
    let r4096 = scope.get(h_r4096);
    let _ = call_h!(scope, h_mt, &[r4096]);
    let mut make_us = Vec::with_capacity(21);
    for _ in 0..21 {
        let t0 = Instant::now();
        let arg = scope.get(h_r4096);
        let _ = call_h!(scope, h_mt, &[arg]);
        make_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    scope.vm().collect_major().unwrap();
    let make_4096_median_us = median(make_us.clone());

    for &(row_count, iters) in &[(1usize, 50_000usize), (4096usize, 5_000usize)] {
        let rows = call_h!(scope, h_mr, &[JsValue::from_f64(row_count as f64)]);
        let h_r = scope.root(rows);
        let rv = scope.get(h_r);
        let tbl = call_h!(scope, h_mt, &[rv]);
        let h_t = scope.root(tbl);
        let tv = scope.get(h_t);
        let slab = scope
            .vm()
            .host_data::<TableHandle>(tv)
            .unwrap()
            .0
            .slab
            .clone();
        let slab_bytes = slab.as_bytes();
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
        let mut out = SummaryOut {
            total: 0.0,
            matched: 0.0,
        };
        for _ in 0..100 {
            assert_eq!(
                unsafe { (fn_ptr)(raw_args.as_ptr(), (&raw mut out).cast()) },
                0
            );
        }
        let tv = scope.get(h_t);
        let _ = call_h!(scope, h_ld, &[tv, JsValue::from_f64(100.0)]);
        let (mut alone_ns, mut js_ns, mut empty_ns) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..9 {
            let t0 = Instant::now();
            let mut sink = 0.0f64;
            for _ in 0..iters {
                let _ = unsafe { (fn_ptr)(raw_args.as_ptr(), (&raw mut out).cast()) };
                sink += out.total;
            }
            std::hint::black_box(sink);
            alone_ns.push(t0.elapsed().as_secs_f64() * 1e9 / iters as f64);

            let t1 = Instant::now();
            let tv = scope.get(h_t);
            let res = call_h!(scope, h_ld, &[tv, JsValue::from_f64(iters as f64)]);
            std::hint::black_box(res);
            js_ns.push(t1.elapsed().as_secs_f64() * 1e9 / iters as f64);

            let t2 = Instant::now();
            let res = call_h!(scope, h_le, &[JsValue::from_f64(iters as f64)]);
            std::hint::black_box(res);
            empty_ns.push(t2.elapsed().as_secs_f64() * 1e9 / iters as f64);
        }
        let (alone, js_total, empty) = (median(alone_ns), median(js_ns), median(empty_ns));
        println!(
            "BENCH rows={row_count} slab_bytes={} iters={iters}: alone={alone:.1}ns js_total={js_total:.1}ns js_loop={empty:.1}ns overhead_gross={:.1}ns overhead_net={:.1}ns last_total={} last_matched={}",
            slab_bytes.len(),
            js_total - alone,
            js_total - alone - empty,
            out.total,
            out.matched
        );
    }
    println!(
        "BENCH make_table_4096: median={make_4096_median_us:.1}us (min={:.1}us max={:.1}us)",
        make_us.iter().copied().fold(f64::INFINITY, f64::min),
        make_us.iter().copied().fold(0.0f64, f64::max),
    );
}

#[test]
fn enforces_array_accessors_holes_oversized_proxy_exact_arity_and_http_without_direct() {
    let item_schema = TableSchema {
        name: "Item".into(),
        columns: vec![col("x", TableScalar::F64)],
    };
    let note_schema = TableSchema {
        name: "Note".into(),
        columns: vec![col("text", TableScalar::Str)],
    };
    let take_one = DirectFunction {
        name: "takeOne".into(),
        params: vec![DirectParam::Table(item_schema.clone()), DirectParam::Number],
        ret: DirectReturn::Number,
    };
    unsafe extern "C" fn take_one_fn(args: *const abi::DirectArg, out: *mut c_void) -> i32 {
        let view = &(*args).view;
        let bytes = core::slice::from_raw_parts(view.bytes.data, view.bytes.length);
        let rows_off = exact_slab::get32(bytes, 40) as usize;
        let count = exact_slab::get32(bytes, 24) as usize;
        let mut sum = (*args.add(1)).number;
        for i in 0..count {
            sum += exact_slab::read_f64(&bytes[rows_off + i * 8..], 0);
        }
        out.cast::<f64>().write(sum);
        0
    }
    let trailer = DirectTrailer {
        tables: vec![item_schema, note_schema],
        functions: vec![take_one.clone()],
    };
    let lib = make_library(vec![(
        "takeOne".into(),
        take_one.digest(),
        take_one_fn as *const c_void,
    )]);

    // 1.6 oversized Proxy array rejected before iterating a single element; 2.5 non-array rejected,
    // own accessor and prototype-filled hole read as JS reads them; 2.7 extra arg rejected.
    let js = r#"
import { takeOne } from "exact:app";
import { table } from "exact:table";
function run() {
  // 2.5: array-like non-Array rejected
  let nonArrOk = false;
  try { table.Item({ length: 1, 0: { x: 1 } }); } catch (e) { nonArrOk = /array/.test(String(e)); }

  // 1.6: oversized Proxy around Array fails before touching element 0
  let hits = 0;
  let oversizedOk = false;
  const huge = new Proxy([], {
    get(_t, k) {
      if (k === "length") return 600000;
      hits++;
      return { x: 1 };
    }
  });
  try { table.Item(huge); } catch (e) { oversizedOk = /16 MiB/.test(String(e)); }

  // 2.5: real Array with own accessor at index 0
  const withGetter = [{ x: 10 }];
  Object.defineProperty(withGetter, 0, { get() { return { x: 7 }; }, enumerable: true, configurable: true });
  const fromGetter = takeOne(table.Item(withGetter), 0);

  // 2.5: sparse Array with hole inheriting from Array.prototype
  const proto = Object.create(Array.prototype);
  proto[0] = { x: 4 };
  const sparse = new Array(2);
  sparse[1] = { x: 5 };
  Object.setPrototypeOf(sparse, proto);
  const fromHole = takeOne(table.Item(sparse), 0);

  // 2.7: extra argument rejected
  let extraArgOk = false;
  try { takeOne(table.Item([{ x: 1 }]), 2, 999); } catch (e) { extraArgOk = /expects 2 arguments, got 3/.test(String(e)); }

  // 1.6: string pool exceeding 16 MiB throws RangeError (not TypeError).
  const big = "x".repeat(1024 * 1024);
  const bigRows = [];
  for (let i = 0; i < 17; i++) bigRows.push({ text: big });
  let strBudgetRange = false;
  try { table.Note(bigRows); } catch (e) { strBudgetRange = e instanceof RangeError; }

  return JSON.stringify({ nonArrOk, oversizedOk, hits, fromGetter, fromHole, extraArgOk, strBudgetRange });
}
"#;
    let ibc = compile_direct_ibc(js, &trailer);
    let mut plan = PlanBuilder::new(0, 0);
    let str_ty = plan.primitive(exact_plan::TypeKind::String);
    plan.source("run", &[], str_ty);
    let plan = plan.finish().unwrap();

    let mut carrier = IbexAppCarrier::from_plan(plan.clone(), ibc.clone(), EngineConfig::default())
        .unwrap()
        .with_direct_libraries(vec![lib])
        .unwrap();
    let empty_args = Value::list(vec![]).to_bytes();
    let Reply::Called(Ok(bytes)) = carrier.reply(None, "run", &empty_args) else {
        panic!("expected text result");
    };
    let val = Value::from_bytes(&bytes).unwrap();
    assert_eq!(
        val.as_str().unwrap(),
        r#"{"nonArrOk":true,"oversizedOk":true,"hits":0,"fromGetter":7,"fromHole":9,"extraArgOk":true,"strBudgetRange":true}"#
    );

    // 3.3: HTTP transport installed without direct libraries still triggers refuse_unbound_direct.
    struct NoopTransport;
    impl exact_service_http::HttpTransport for NoopTransport {
        fn resolve_ips(&self, _: &str) -> Result<Vec<std::net::IpAddr>, String> {
            Err("unused".into())
        }
        fn send_hop(
            &self,
            _: &exact_service_http::HttpRequest,
            _: std::net::IpAddr,
            _: &mut dyn FnMut(usize) -> Result<(), exact_service_http::CarrierError>,
        ) -> Result<
            exact_service_http::HttpResponse<Box<dyn std::io::Read>>,
            exact_service_http::CarrierError,
        > {
            Err(exact_service_http::CarrierError::Transport("unused".into()))
        }
    }
    impl crate::JsHttpTransport for NoopTransport {}
    let mut http_only = IbexAppCarrier::from_plan(plan, ibc, EngineConfig::default())
        .unwrap()
        .with_http_transport(Arc::new(NoopTransport))
        .unwrap();
    let Reply::Called(Err(fail)) = http_only.reply(None, "run", &empty_args) else {
        panic!("expected unbound direct refusal");
    };
    assert!(
        fail.message.contains("exact:app") && !fail.message.contains("Gate 1 refusal"),
        "expected refuse_unbound_direct message, got: {}",
        fail.message
    );
}
