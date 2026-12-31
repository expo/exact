//! Reproducible 4,096-row typed-table benchmark comparing Rust, Swift, and Kotlin (JVM)
//! side-by-side in release mode: turn read, direct read, `TableBuilder` build, `Table` from
//! array/list build, and collection `filter` + `sort` (`LLP 1279` step 6b).

use exact_library_build::{codegen::ContractPlans, host_target, CrateType, Language, Package};
use exact_plan::builder::PlanBuilder;
use exact_plan::TypeKind;
use std::fs;
use std::path::Path;
use std::process::Command;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn bench_plans() -> ContractPlans {
    let mut b = PlanBuilder::new(0, 0);
    let num = b.primitive(TypeKind::Number);
    let boolean = b.primitive(TypeKind::Bool);
    let string = b.primitive(TypeKind::String);
    let order = b.record(
        "Order",
        &[
            ("price", num),
            ("quantity", num),
            ("active", boolean),
            ("name", string),
        ],
    );
    let orders_list = b.list(order);
    b.source("sumTurn", &[orders_list], num);
    b.source("buildTurn", &[num], orders_list);
    b.source("filterSortTurn", &[orders_list], num);
    ContractPlans::from_plan(b.finish().unwrap())
}

const BENCH_CONTRACT: &str = r#"type Order = {
  price: number,
  quantity: number,
  active: bool,
  name: string,
}

component App:
  resource s = sumTurn(empty()) as shape number
  resource b = buildTurn(4096) as shape Order[] else empty()
  resource f = filterSortTurn(empty()) as shape number
  view:
    text `${s}`
"#;

const BENCH_RUST: &str = r#"use exact_app::{Error, Rows, Table, TableBuilder};
use exact_types::Order;

#[derive(Default)]
struct BenchApp;

exact_app::export!(BenchApp: sumTurn, buildTurn, filterSortTurn; sum_direct, build_direct, build_array_direct, empty_direct);

impl BenchApp {
    async fn sum_turn(&self, orders: Table<Order>) -> Result<f64, Error> {
        let mut total = 0.0;
        for row in orders.iter() {
            if row.active() {
                total += row.price() * row.quantity();
            }
        }
        Ok(total)
    }

    async fn build_turn(&self, n: f64) -> Result<Table<Order>, Error> {
        Ok(build_direct(n))
    }

    async fn filter_sort_turn(&self, orders: Table<Order>) -> Result<f64, Error> {
        let mut kept: Vec<_> = orders.iter().filter(|r| r.active() && r.price() > 50.0).collect();
        kept.sort_by(|a, b| a.name().cmp(b.name()));
        Ok(kept.len() as f64)
    }
}

fn sum_direct(orders: Rows<'_, Order>) -> f64 {
    let mut total = 0.0;
    for row in orders.iter() {
        if row.active() {
            total += row.price() * row.quantity();
        }
    }
    total
}

fn empty_direct(_orders: Rows<'_, Order>) -> f64 {
    0.0
}

fn build_direct(n: f64) -> Table<Order> {
    let count = n as usize;
    let mut b = TableBuilder::<Order>::with_capacity(count);
    for i in 0..count {
        let _ = b.push(Order {
            price: (i % 97) as f64,
            quantity: (1 + (i % 13)) as f64,
            active: i % 3 != 0,
            name: format!("order-{i}"),
        });
    }
    b.finish()
}

fn build_array_direct(n: f64) -> Table<Order> {
    let count = n as usize;
    let mut rows = Vec::with_capacity(count);
    for i in 0..count {
        rows.push(Order {
            price: (i % 97) as f64,
            quantity: (1 + (i % 13)) as f64,
            active: i % 3 != 0,
            name: format!("order-{i}"),
        });
    }
    Table::from(rows)
}
"#;

const BENCH_SWIFT: &str = r#"import ExactApp
import ExactTypes

final class BenchApp {
    func sumTurn(_ orders: Table<Order>) -> Double {
        var total = 0.0
        for row in orders {
            if row.active {
                total += row.price * row.quantity
            }
        }
        return total
    }

    func buildTurn(_ n: Double) throws -> Table<Order> {
        try buildDirect(n)
    }

    func filterSortTurn(_ orders: Table<Order>) -> Double {
        let kept = orders.filter { $0.active && $0.price > 50.0 }.sorted { $0.name < $1.name }
        return Double(kept.count)
    }
}

func sumDirect(_ orders: Rows<Order>) -> Double {
    var total = 0.0
    for row in orders {
        if row.active {
            total += row.price * row.quantity
        }
    }
    return total
}

func emptyDirect(_ orders: Rows<Order>) -> Double {
    0.0
}

func buildDirect(_ n: Double) throws -> Table<Order> {
    let count = Int(n)
    var b = TableBuilder<Order>(capacity: count)
    for i in 0..<count {
        try b.push(Order(
            price: Double(i % 97),
            quantity: Double(1 + (i % 13)),
            active: i % 3 != 0,
            name: "order-\(i)"
        ))
    }
    return b.finish()
}

func buildArrayDirect(_ n: Double) throws -> Table<Order> {
    let count = Int(n)
    var rows: [Order] = []
    rows.reserveCapacity(count)
    for i in 0..<count {
        rows.append(Order(
            price: Double(i % 97),
            quantity: Double(1 + (i % 13)),
            active: i % 3 != 0,
            name: "order-\(i)"
        ))
    }
    return try Table(rows)
}

let exactApp = exactExport(BenchApp.self, "sumTurn", "buildTurn", "filterSortTurn", direct: "sumDirect", "buildDirect", "buildArrayDirect", "emptyDirect")
"#;

const BENCH_KOTLIN_BEFORE: &str = r#"import exact.app.*
import exact.types.*

class BenchApp {
    fun sumTurn(orders: Table<Order>): Double {
        var total = 0.0
        for (row in orders) {
            if (row.active) {
                total += row.price * row.quantity
            }
        }
        return total
    }

    fun buildTurn(n: Double): Table<Order> = buildDirect(n)

    fun filterSortTurn(orders: Table<Order>): Double {
        val kept = orders.filter { it.active && it.price > 50.0 }.sortedBy { it.name }
        return kept.size.toDouble()
    }
}

fun sumDirect(orders: Rows<Order>): Double {
    var total = 0.0
    for (row in orders) {
        if (row.active) {
            total += row.price * row.quantity
        }
    }
    return total
}

fun emptyDirect(orders: Rows<Order>): Double = 0.0

fun buildDirect(n: Double): Table<Order> {
    val count = n.toInt()
    val b = TableBuilder(Order, count)
    for (i in 0 until count) {
        b.push(Order(
            price = (i % 97).toDouble(),
            quantity = (1 + (i % 13)).toDouble(),
            active = i % 3 != 0,
            name = "order-$i",
        ))
    }
    return b.finish()
}

fun buildArrayDirect(n: Double): Table<Order> {
    val count = n.toInt()
    val rows = ArrayList<Order>(count)
    for (i in 0 until count) {
        rows.add(Order(
            price = (i % 97).toDouble(),
            quantity = (1 + (i % 13)).toDouble(),
            active = i % 3 != 0,
            name = "order-$i",
        ))
    }
    return Table.fromList(Order, rows)
}

val exactApp = exactExport(::BenchApp, "sumTurn", "buildTurn", "filterSortTurn", direct = listOf("sumDirect", "buildDirect", "buildArrayDirect", "emptyDirect"))
"#;

const BENCH_DRIVER_C: &str = r#"#define _POSIX_C_SOURCE 200809L
#include "exact_library.h"
#include <dlfcn.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1e6 + (double)ts.tv_nsec * 1e-3;
}
static int cmp_d(const void *a, const void *b) {
    double da = *(const double *)a, db = *(const double *)b;
    return (da > db) - (da < db);
}
static void wake_noop(void *c, uint64_t o) { (void)c; (void)o; }
static size_t put_u32(uint8_t *b, size_t n, uint32_t v) { memcpy(b+n, &v, 4); return n+4; }
static size_t put_f64(uint8_t *b, size_t n, double v) { memcpy(b+n, &v, 8); return n+8; }
static size_t put_str(uint8_t *b, size_t n, const char *s) {
    uint32_t len = (uint32_t)strlen(s);
    b[n++] = EXACT_TEXT; n = put_u32(b, n, len); memcpy(b+n, s, len); return n + len;
}

static size_t encode_call_with_table(uint8_t *ev, uint64_t call_id, const char *source, int with_open) {
    size_t n = 0;
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, with_open ? 2 : 1);
    if (with_open) {
        ev[n++] = EXACT_LIST; n = put_u32(ev, n, 2);
        ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_OPENED);
        ev[n++] = EXACT_BOOL; ev[n++] = 0;
    }
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 5);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_CALL);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)call_id);
    n = put_str(ev, n, source);
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 0);
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 1);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, 0.0);
    return n;
}

static double run_turn_with_table(const exact_library *lib, void *app, uint64_t call_id, const char *source, exact_view *v) {
    uint8_t ev[256];
    size_t n = encode_call_with_table(ev, call_id, source, 0);
    exact_batch in = { { ev, n }, v, 1 };
    exact_batch out = { { NULL, 0 }, NULL, 0 };
    if (lib->turn(app, &in, &out) != 0) { fprintf(stderr, "turn failed for %s\n", source); exit(9); }
    double ans = -1.0;
    if (out.records.data && out.records.length >= 25) {
        /* Locate last EXACT_NUMBER (the answer value). */
        for (size_t i = 0; i + 9 <= out.records.length; i++) {
            if (out.records.data[i] == EXACT_NUMBER) {
                memcpy(&ans, out.records.data + i + 1, 8);
            }
        }
    }
    lib->release(app);
    return ans;
}

int main(int argc, char **argv) {
    if (argc < 4) return 1;
    const char *label = argv[1];
    const char *dylib = argv[2];
    const char *entry_sym = argv[3];

    void *dl = dlopen(dylib, RTLD_NOW);
    if (!dl) { fprintf(stderr, "dlopen %s: %s\n", dylib, dlerror()); return 2; }
    typedef const exact_library *(*entry_fn)(const exact_platform *);
    entry_fn fn = (entry_fn)dlsym(dl, entry_sym);
    if (!fn) { fprintf(stderr, "dlsym %s: %s\n", entry_sym, dlerror()); return 3; }
    const exact_library *lib = fn(NULL);
    if (!lib || lib->function_count < 4) { fprintf(stderr, "bad lib (%zu fns)\n", lib ? lib->function_count : 0); return 4; }

    typedef int32_t (*direct_fn)(const exact_direct_arg *, void *);
    direct_fn sum_direct = (direct_fn)lib->functions[0];
    direct_fn build_direct = (direct_fn)lib->functions[1];
    direct_fn build_arr_direct = (direct_fn)lib->functions[2];
    direct_fn empty_direct = (direct_fn)lib->functions[3];

    /* Build a canonical 4,096-row IBSL v1 slab using the library's own buildDirect. */
    exact_direct_arg n_arg = {0}; n_arg.number = 4096.0;
    exact_view built = {0};
    if (build_direct(&n_arg, &built) != 0) { fprintf(stderr, "buildDirect failed\n"); return 5; }
    uint8_t *slab = (uint8_t *)malloc(built.bytes.length);
    memcpy(slab, built.bytes.data, built.bytes.length);
    size_t slab_len = built.bytes.length;
    if (lib->drop_view && built.handle) lib->drop_view(built.handle);

    /* Open library once and send EXACT_OPENED. */
    exact_host host = { 1, NULL, wake_noop };
    void *app = lib->open(&host);
    if (!app) { fprintf(stderr, "open failed\n"); return 6; }
    {
        uint8_t ev[64]; size_t n = 0;
        ev[n++] = EXACT_LIST; n = put_u32(ev, n, 1);
        ev[n++] = EXACT_LIST; n = put_u32(ev, n, 2);
        ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_OPENED);
        ev[n++] = EXACT_BOOL; ev[n++] = 0;
        exact_batch in = { { ev, n }, NULL, 0 };
        exact_batch out = { { NULL, 0 }, NULL, 0 };
        if (lib->turn(app, &in, &out) != 0) return 7;
        lib->release(app);
    }

    exact_view view = { 100, { slab, slab_len } };
    exact_direct_arg v_arg = {0}; v_arg.view = view;
    double direct_res = 0.0;
    if (sum_direct(&v_arg, &direct_res) != 0) { fprintf(stderr, "sumDirect failed\n"); return 8; }
    double turn_res = run_turn_with_table(lib, app, 1, "sumTurn", &view);
    double fs_res = run_turn_with_table(lib, app, 2, "filterSortTurn", &view);
    if (fabs(direct_res - turn_res) > 1e-6) {
        fprintf(stderr, "%s mismatch: direct=%.2f turn=%.2f\n", label, direct_res, turn_res);
        return 10;
    }

    const int WARMUP = 150;
    const int SAMPLES = 250;
    double times[250];
    uint64_t cid = 10;

    /* 1. Direct read (4,096 rows) */
    for (int i = 0; i < WARMUP; i++) sum_direct(&v_arg, &direct_res);
    for (int i = 0; i < SAMPLES; i++) {
        double t0 = now_us();
        for (int k = 0; k < 20; k++) sum_direct(&v_arg, &direct_res);
        times[i] = (now_us() - t0) / 20.0;
    }
    qsort(times, SAMPLES, sizeof(double), cmp_d);
    double dir_p50 = times[SAMPLES/2], dir_p95 = times[SAMPLES*95/100];

    /* 2. Turn read (4,096 rows) */
    for (int i = 0; i < WARMUP; i++) { view.handle = cid + 1000; run_turn_with_table(lib, app, cid++, "sumTurn", &view); }
    for (int i = 0; i < SAMPLES; i++) {
        view.handle = cid + 1000;
        double t0 = now_us();
        run_turn_with_table(lib, app, cid++, "sumTurn", &view);
        times[i] = now_us() - t0;
    }
    qsort(times, SAMPLES, sizeof(double), cmp_d);
    double turn_p50 = times[SAMPLES/2], turn_p95 = times[SAMPLES*95/100];

    /* 3. Build 4,096 rows via TableBuilder */
    for (int i = 0; i < WARMUP/2; i++) {
        exact_view v = {0}; build_direct(&n_arg, &v);
        if (lib->drop_view && v.handle) lib->drop_view(v.handle);
    }
    for (int i = 0; i < SAMPLES; i++) {
        exact_view v = {0};
        double t0 = now_us();
        build_direct(&n_arg, &v);
        times[i] = now_us() - t0;
        if (lib->drop_view && v.handle) lib->drop_view(v.handle);
    }
    qsort(times, SAMPLES, sizeof(double), cmp_d);
    double bld_p50 = times[SAMPLES/2], bld_p95 = times[SAMPLES*95/100];

    /* 4. Build 4,096 rows via Table(array) / Table.fromList */
    for (int i = 0; i < WARMUP/2; i++) {
        exact_view v = {0}; build_arr_direct(&n_arg, &v);
        if (lib->drop_view && v.handle) lib->drop_view(v.handle);
    }
    for (int i = 0; i < SAMPLES; i++) {
        exact_view v = {0};
        double t0 = now_us();
        build_arr_direct(&n_arg, &v);
        times[i] = now_us() - t0;
        if (lib->drop_view && v.handle) lib->drop_view(v.handle);
    }
    qsort(times, SAMPLES, sizeof(double), cmp_d);
    double arr_p50 = times[SAMPLES/2], arr_p95 = times[SAMPLES*95/100];

    /* 5. Filter + sort (4,096 rows) */
    for (int i = 0; i < WARMUP/2; i++) { view.handle = cid + 1000; run_turn_with_table(lib, app, cid++, "filterSortTurn", &view); }
    for (int i = 0; i < SAMPLES; i++) {
        view.handle = cid + 1000;
        double t0 = now_us();
        run_turn_with_table(lib, app, cid++, "filterSortTurn", &view);
        times[i] = now_us() - t0;
    }
    qsort(times, SAMPLES, sizeof(double), cmp_d);
    double fs_p50 = times[SAMPLES/2], fs_p95 = times[SAMPLES*95/100];

    /* 6. Empty direct call taking Rows<Order> (nanoseconds) */
    double empty_res = 0.0;
    if (empty_direct(&v_arg, &empty_res) != 0) { fprintf(stderr, "emptyDirect failed\n"); return 11; }
    for (int i = 0; i < WARMUP * 10; i++) empty_direct(&v_arg, &empty_res);
    for (int i = 0; i < SAMPLES; i++) {
        double t0 = now_us();
        for (int k = 0; k < 1000; k++) empty_direct(&v_arg, &empty_res);
        times[i] = (now_us() - t0); /* us per 1000 calls == ns per call */
    }
    qsort(times, SAMPLES, sizeof(double), cmp_d);
    double emp_p50 = times[SAMPLES/2], emp_p95 = times[SAMPLES*95/100];

    printf("BENCH %-7s (slab=%zuB sum=%.0f kept=%.0f): empty_direct=%.1f/%.1fns | direct_read=%.2f/%.2fus | turn_read=%.2f/%.2fus | build_builder=%.2f/%.2fus | build_list=%.2f/%.2fus | filter_sort=%.2f/%.2fus\n",
        label, slab_len, direct_res, fs_res,
        emp_p50, emp_p95, dir_p50, dir_p95, turn_p50, turn_p95, bld_p50, bld_p95, arr_p50, arr_p95, fs_p50, fs_p95);

    lib->close(app);
    free(slab);
    return 0;
}
"#;

#[test]
#[ignore = "benchmarks 4,096-row typed tables across Rust, Swift, and Kotlin JVM in release mode"]
fn benchmark_4096_row_tables_rust_swift_kotlin() {
    let uptime = Command::new("uptime")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    eprintln!("UPTIME: {uptime}");

    let dir = tempfile::tempdir().unwrap();
    let driver_c = dir.path().join("bench_driver.c");
    let driver_bin = dir.path().join("bench_driver");
    fs::write(&driver_c, BENCH_DRIVER_C).unwrap();
    let cc = Command::new("xcrun")
        .args(["clang", "-O2", "-std=c11", "-I"])
        .arg(repo_root().join("app-library/abi/include"))
        .arg(&driver_c)
        .args(["-o"])
        .arg(&driver_bin)
        .status()
        .unwrap();
    assert!(cc.success());

    let plans = bench_plans();
    let target = host_target();
    let work = dir.path().join("work");

    let langs: &[(&str, Language, &str, &str)] = &[
        ("Rust", Language::Rust, BENCH_RUST, "exact_library_rust"),
        ("Swift", Language::Swift, BENCH_SWIFT, "exact_library_swift"),
        (
            "Kotlin",
            Language::Kotlin,
            BENCH_KOTLIN_BEFORE,
            "exact_library_kotlin",
        ),
    ];

    for &(label, lang, src, sym) in langs {
        if !exact_library_build::test_compiler(lang) {
            continue;
        }
        let app = dir.path().join(format!("app-{label}"));
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("app.json"),
            format!(r#"{{"app":{{"id":"dev.exact.bench{label}","name":"Bench{label}"}}}}"#),
        )
        .unwrap();
        fs::write(app.join("app.contract"), BENCH_CONTRACT).unwrap();
        fs::write(app.join(lang.file_name()), src).unwrap();

        let pkg = Package {
            app: &app,
            root: repo_root(),
            work: &work.join(label),
            target: &target,
            crate_type: CrateType::Cdylib,
            env: &[],
            plans: Some(&plans),
        };
        let built = pkg.build_lang(lang, true).expect("build release cdylib");
        let out = Command::new(&driver_bin)
            .args([label, built.library.to_str().unwrap(), sym])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{label} driver failed ({:?}):\nstdout: {}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        print!("{}", String::from_utf8_lossy(&out.stdout));
    }
}
