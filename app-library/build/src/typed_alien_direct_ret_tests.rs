//! Tests and call-cost benchmarks for Alien direct functions returning Unit (`nil`/`()`/`Unit`)
//! or String (`str`), both infallible and fallible `(Result <T> i64)` (LLP 1279 Step 6c Item 6).

use crate::{codegen::ContractPlans, host_target, CrateType, Language, Package};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn run_c_driver(dir: &Path, driver_src: &str) -> std::process::Output {
    let root = repo_root();
    let driver_c = dir.join("driver.c");
    let driver_bin = dir.join("driver");
    fs::write(&driver_c, driver_src).unwrap();
    let cc = Command::new("cc")
        .args(["-std=c11", "-O2"])
        .arg("-I")
        .arg(root.join("app-library/abi/include"))
        .arg("-I")
        .arg(root.join("app-library/c"))
        .arg(&driver_c)
        .args(["-lpthread", "-o"])
        .arg(&driver_bin)
        .output()
        .unwrap();
    assert!(
        cc.status.success(),
        "compile C driver failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    Command::new(&driver_bin).output().unwrap()
}

fn build_alien_app(dir: &Path, app_aln: &str, plans: &ContractPlans, release: bool) -> PathBuf {
    let app = dir.join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.alndirect","name":"AlienDirect"}}"#,
    )
    .unwrap();
    fs::write(app.join("app.aln"), app_aln).unwrap();
    let work = dir.join("work");
    let target = host_target();
    Package {
        app: &app,
        root: repo_root(),
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(plans),
    }
    .build_lang(Language::Alien, release)
    .unwrap()
    .library
}

#[test]
fn item6_direct_call_cost_benchmark() {
    if !crate::test_compiler(Language::Alien) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("app.contract"),
        "type Row = { id: number, amount: number }\ncomponent App:\n  view:\n    text \"ok\"\n",
    )
    .unwrap();
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    let row = b.record("Row", &[("id", num), ("amount", num)]);
    let rows = b.list(row);
    b.source("noop", &[rows], num);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let app_aln = r#"(import exact_app)
(import exact_types)

(def exact-direct () -> str "addNums, makeRows, sumRows")

(def add-nums ((a f64) (b f64)) -> f64
  (f64+ a b))

(def- build-loop ((b RowBuilder) (i i64) (n i64)) -> RowTable !ffi
  (if (>= i n)
    (let ((tbl (Row-builder-finish b)))
      (if (null tbl) (error "oom") tbl))
    (progn
      (Row-builder-push b (make-Row (f64 i) (f64 (* i 2))))
      (build-loop b (+ i 1) n))))

(def make-rows ((n f64)) -> RowTable !ffi
  (build-loop (Row-builder-new) 0 (f64->int n)))

(def- sum-loop ((rows RowRows) (i i64) (n i64) (acc f64)) -> f64 !ffi
  (if (>= i n)
    acc
    (sum-loop rows (+ i 1) n (f64+ acc (Row-rows-amount rows i)))))

(def sum-rows ((rows RowRows)) -> f64 !ffi
  (sum-loop rows 0 (Row-rows-len rows) 0.0))
"#;
    let lib_path = build_alien_app(dir.path(), app_aln, &plans, true);
    let lib_escaped = lib_path.to_string_lossy().replace('\\', "\\\\");

    let driver = format!(
        r#"#include "exact_app.h"
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t now_ns(void) {{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}}

static int cmp_d(const void *a, const void *b) {{
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}}

int main(void) {{
    void *h = dlopen("{lib_escaped}", RTLD_NOW | RTLD_NODELETE);
    if (!h) return 1;
    exact_library_entry *entry = (exact_library_entry *)dlsym(h, "exact_library_alien");
    exact_platform plat = {{ NULL, NULL }};
    const exact_library *lib = entry(&plat);
    if (lib->function_count != 3) return 2;
    exact_direct_fn add_fn = (exact_direct_fn)lib->functions[0];
    exact_direct_fn make_fn = (exact_direct_fn)lib->functions[1];
    exact_direct_fn sum_fn = (exact_direct_fn)lib->functions[2];

    /* 1. addNums latency (5 rounds x 200,000 calls, median ns/call). */
    exact_direct_arg args[2];
    args[0].number = 1.5;
    args[1].number = 2.5;
    double out = 0.0;
    for (int i = 0; i < 10000; i++) {{
        if (add_fn(args, &out) != 0) return 3;
    }}
    double add_ns[5];
    double sink = 0.0;
    for (int r = 0; r < 5; r++) {{
        uint64_t t0 = now_ns();
        for (int i = 0; i < 200000; i++) {{
            args[0].number = (double)i;
            add_fn(args, &out);
            sink += out;
        }}
        uint64_t t1 = now_ns();
        add_ns[r] = (double)(t1 - t0) / 200000.0;
    }}
    qsort(add_ns, 5, sizeof(double), cmp_d);

    /* 2. Build a 4,096-row IBSL slab via makeRows and benchmark sumRows (5 rounds x 2,000 calls). */
    args[0].number = 4096.0;
    exact_view tbl = {{0}};
    if (make_fn(args, &tbl) != 0) return 4;
    args[0].view = tbl;
    for (int i = 0; i < 200; i++) {{
        if (sum_fn(args, &out) != 0) return 5;
    }}
    if (out != 4095.0 * 4096.0) {{ fprintf(stderr, "bad sum=%f\n", out); return 6; }}
    double sum_us[5];
    for (int r = 0; r < 5; r++) {{
        uint64_t t0 = now_ns();
        for (int i = 0; i < 2000; i++) {{
            sum_fn(args, &out);
            sink += out;
        }}
        uint64_t t1 = now_ns();
        sum_us[r] = (double)(t1 - t0) / (2000.0 * 1000.0);
    }}
    qsort(sum_us, 5, sizeof(double), cmp_d);
    lib->drop_view(tbl.handle);

    printf("BENCH_ADD_NS=%.2f BENCH_READ4096_US=%.2f sink=%.0f\n", add_ns[2], sum_us[2], sink);
    return 0;
}}
"#
    );
    let out = run_c_driver(dir.path(), &driver);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    eprintln!("{stdout}");
    assert!(
        out.status.success(),
        "item6 benchmark failed ({:?}):\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
}

#[test]
fn item6_direct_unit_and_string_returns_c_abi() {
    if !crate::test_compiler(Language::Alien) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let string = b.primitive(exact_plan::TypeKind::String);
    b.source("placeholder", &[], string);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let app_aln = r#"(import exact_app)

(def exact-direct () -> str "ping, pingParens, checkErr, greet, greetErr, badUtf8")

(def ping ((_n f64)) -> nil
  nil)

(def ping-parens ((_n f64)) -> ()
  nil)

(def check-err ((x f64)) -> (Result Unit i64)
  (if (f64< x 0.0) (Err 7) (Ok nil)))

(def greet ((name str)) -> str
  (if (= (len name) 0) "" (cat "hi:" name)))

(def greet-err ((name str)) -> (Result str i64)
  (if (equal name "bad") (Err 9) (Ok (cat "ok:" name))))

(def bad-utf8 () -> str
  (let ((sb (strbuf-new 2)))
    (strbuf-to-str (strbuf-push-byte! (strbuf-push-byte! sb 255) 254))))
"#;
    let lib_path = build_alien_app(dir.path(), app_aln, &plans, true);
    let lib_escaped = lib_path.to_string_lossy().replace('\\', "\\\\");

    let driver = format!(
        r#"#include "exact_app.h"
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t now_ns(void) {{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}}

static int cmp_d(const void *a, const void *b) {{
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}}

int main(void) {{
    void *h = dlopen("{lib_escaped}", RTLD_NOW | RTLD_NODELETE);
    if (!h) {{ fprintf(stderr, "dlopen: %s\n", dlerror()); return 1; }}
    exact_library_entry *entry = (exact_library_entry *)dlsym(h, "exact_library_alien");
    exact_platform plat = {{ NULL, NULL }};
    const exact_library *lib = entry(&plat);
    if (lib->function_count != 6) {{ fprintf(stderr, "fn count=%zu\n", lib->function_count); return 2; }}
    exact_direct_fn ping_fn = (exact_direct_fn)lib->functions[0];
    exact_direct_fn ping_p_fn = (exact_direct_fn)lib->functions[1];
    exact_direct_fn check_fn = (exact_direct_fn)lib->functions[2];
    exact_direct_fn greet_fn = (exact_direct_fn)lib->functions[3];
    exact_direct_fn greet_err_fn = (exact_direct_fn)lib->functions[4];
    exact_direct_fn bad_utf8_fn = (exact_direct_fn)lib->functions[5];

    /* 1. Unit returns tolerate out == NULL. */
    exact_direct_arg a1;
    a1.number = 42.0;
    if (ping_fn(&a1, NULL) != 0) return 10;
    if (ping_p_fn(&a1, NULL) != 0) return 11;
    if (check_fn(&a1, NULL) != 0) return 12;
    a1.number = -1.0;
    if (check_fn(&a1, NULL) != 7) return 13;

    /* 2. String return: UTF-8 non-empty + drop_view. */
    const char *utf8 = "h\xc3\xa9llo";
    a1.bytes.data = (const uint8_t *)utf8;
    a1.bytes.length = strlen(utf8);
    exact_view out_v = {{0}};
    if (greet_fn(&a1, &out_v) != 0) return 20;
    const char *want = "hi:h\xc3\xa9llo";
    if (out_v.handle == 0 || out_v.bytes.length != strlen(want)
        || memcmp(out_v.bytes.data, want, out_v.bytes.length) != 0) {{
        fprintf(stderr, "greet mismatch h=%llu len=%zu\n", (unsigned long long)out_v.handle, out_v.bytes.length);
        return 21;
    }}
    lib->drop_view(out_v.handle);

    /* 3. String return: empty fast path returns handle == 0, length == 0. */
    a1.bytes.data = (const uint8_t *)"";
    a1.bytes.length = 0;
    out_v.handle = 999u; out_v.bytes.data = (const uint8_t *)1; out_v.bytes.length = 999u;
    if (greet_fn(&a1, &out_v) != 0) return 22;
    if (out_v.handle != 0 || out_v.bytes.data != NULL || out_v.bytes.length != 0) {{
        fprintf(stderr, "empty greet did not zero view\n");
        return 23;
    }}

    /* 4. Fallible string return: Ok and Err 9. */
    const char *good = "world";
    a1.bytes.data = (const uint8_t *)good;
    a1.bytes.length = 5;
    if (greet_err_fn(&a1, &out_v) != 0) return 24;
    if (out_v.handle == 0 || out_v.bytes.length != 8 || memcmp(out_v.bytes.data, "ok:world", 8) != 0) return 25;
    lib->drop_view(out_v.handle);

    const char *bad = "bad";
    a1.bytes.data = (const uint8_t *)bad;
    a1.bytes.length = 3;
    if (greet_err_fn(&a1, &out_v) != 9) return 26;

    /* 5. Invalid UTF-8 string return rejected cleanly with -4. */
    if (bad_utf8_fn(NULL, &out_v) != -4) return 27;

    /* 6. Measure ping (Unit) and greet (String) latency. */
    double ping_ns[5], greet_ns[5];
    a1.number = 1.0;
    for (int i = 0; i < 10000; i++) ping_fn(&a1, NULL);
    for (int r = 0; r < 5; r++) {{
        uint64_t t0 = now_ns();
        for (int i = 0; i < 200000; i++) ping_fn(&a1, NULL);
        uint64_t t1 = now_ns();
        ping_ns[r] = (double)(t1 - t0) / 200000.0;
    }}
    qsort(ping_ns, 5, sizeof(double), cmp_d);

    a1.bytes.data = (const uint8_t *)"world";
    a1.bytes.length = 5;
    for (int i = 0; i < 2000; i++) {{ greet_fn(&a1, &out_v); lib->drop_view(out_v.handle); }}
    for (int r = 0; r < 5; r++) {{
        uint64_t t0 = now_ns();
        for (int i = 0; i < 50000; i++) {{
            greet_fn(&a1, &out_v);
            lib->drop_view(out_v.handle);
        }}
        uint64_t t1 = now_ns();
        greet_ns[r] = (double)(t1 - t0) / 50000.0;
    }}
    qsort(greet_ns, 5, sizeof(double), cmp_d);

    printf("BENCH_UNIT_NS=%.2f BENCH_STR_NS=%.2f\n", ping_ns[2], greet_ns[2]);
    return 0;
}}
"#
    );

    let out = run_c_driver(dir.path(), &driver);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    eprintln!("{stdout}");
    assert!(
        out.status.success(),
        "item6 unit/string direct return failed ({:?}):\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
}
