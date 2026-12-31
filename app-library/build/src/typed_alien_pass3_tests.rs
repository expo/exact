//! TDD regression tests for LLP 1279 Step 6c third-pass Alien repairs (Items 2-6).
//! Each test is seen to fail before its fix is applied (W1).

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
        r#"{"app":{"id":"dev.exact.alnpass3","name":"AlienPass3"}}"#,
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
fn item4_waiting_message_queue_scales_linearly_to_100k() {
    if !crate::test_compiler(Language::Alien) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let num = b.primitive(exact_plan::TypeKind::Number);
    let string = b.primitive(exact_plan::TypeKind::String);
    b.source("openSock", &[], string);
    b.source("drainN", &[num], string);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let app_aln = r#"(import exact_app)

(def exact-sources () -> str "openSock, drainN")

(def open-sock () -> Task
  (task-do
    (sock <- (ws-connect "wss://chat.example.test/q" nil nil))
    (state-set sock)
    (task-ok "opened")))

(def- drain-loop ((sock WsSocket) (i i64) (n i64) (bad i64)) -> Task
  (if (>= i n)
    (task-ok (if (= bad 0) (cat "ok:" (number-to-string n)) (cat "bad:" (number-to-string bad))))
    (task-do
      (m <- (ws-recv sock))
      (match m
        ((Err _) (task-fail "E_CLOSED" "closed early"))
        ((Ok msg)
         (let ((ok (equal (WsMsg-data msg) (number-to-string i))))
           (drain-loop sock (+ i 1) n (if ok bad (+ bad 1)))))))))

(def drain-n ((nf f64)) -> Task
  (task-do
    (sock <- (state-get))
    (drain-loop sock 0 (f64->int nf) 0)))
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

static void noop_wake(void *c, uint64_t o) {{ (void)c; (void)o; }}

static uint64_t now_ns(void) {{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}}

static double find_ws_connect_sid(const exact_batch *w) {{
    exact_val_r r = {{ w->records.data, w->records.length, 0 }};
    uint32_t bn = 0;
    if (!exact_val_r_list(&r, &bn)) return 0;
    for (uint32_t i = 0; i < bn; i++) {{
        uint32_t rn = 0; double k = 0, cid = 0, sid = 0;
        if (!exact_val_r_list(&r, &rn) || !exact_val_r_f64(&r, &k)) return 0;
        if ((int)k == EXACT_WS_CONNECT && rn >= 3u) {{
            exact_val_r_f64(&r, &cid);
            exact_val_r_f64(&r, &sid);
            return sid;
        }}
        for (uint32_t f = 1u; f < rn; f++) exact_val_r_skip(&r);
    }}
    return 0;
}}

static int find_answer(const exact_batch *w, char *buf, size_t cap) {{
    if (!w->records.data || !w->records.length) return 0;
    exact_val_r r = {{ w->records.data, w->records.length, 0 }};
    uint32_t bn = 0;
    if (!exact_val_r_list(&r, &bn)) return 0;
    for (uint32_t i = 0; i < bn; i++) {{
        uint32_t rn = 0; double k = 0;
        if (!exact_val_r_list(&r, &rn) || !exact_val_r_f64(&r, &k)) return 0;
        if ((int)k == EXACT_ANSWER && rn == 3u) {{
            double cid = 0; exact_str s = {{0}};
            exact_val_r_f64(&r, &cid); exact_val_r_str(&r, &s);
            size_t n = s.len < cap - 1 ? s.len : cap - 1;
            memcpy(buf, s.data, n); buf[n] = '\0';
            return 1;
        }}
        for (uint32_t f = 1u; f < rn; f++) exact_val_r_skip(&r);
    }}
    return 0;
}}

static double bench_queue(const exact_library *lib, void *inst, double sid, int n, uint64_t *cid) {{
    const int chunk = 500;
    char **payloads = (char **)malloc((size_t)n * sizeof(char *));
    size_t *lens = (size_t *)malloc((size_t)n * sizeof(size_t));
    for (int i = 0; i < n; i++) {{
        payloads[i] = (char *)malloc(16);
        lens[i] = (size_t)snprintf(payloads[i], 16, "%d", i);
    }}

    uint64_t t0 = now_ns();
    for (int off = 0; off < n; off += chunk) {{
        int take = (n - off < chunk) ? (n - off) : chunk;
        exact_buf ev; exact_buf_init(&ev);
        exact_val_w_list(&ev, (uint32_t)take);
        exact_view *views = (exact_view *)malloc((size_t)take * sizeof(exact_view));
        for (int j = 0; j < take; j++) {{
            int idx = off + j;
            views[j].handle = (uint64_t)(idx + 1);
            views[j].bytes.data = (const uint8_t *)payloads[idx];
            views[j].bytes.length = lens[idx];
            exact_val_w_list(&ev, 4u);
            exact_val_w_f64(&ev, (double)EXACT_WS_MESSAGE);
            exact_val_w_f64(&ev, sid);
            exact_val_w_f64(&ev, (double)EXACT_WS_TEXT);
            exact_val_w_some(&ev);
            exact_val_w_f64(&ev, (double)j);
        }}
        exact_batch b = {{ {{ ev.data, ev.len }}, views, (size_t)take }};
        exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
        if (lib->turn(inst, &b, &w) != 0) {{ fprintf(stderr, "enqueue turn failed\n"); exit(20); }}
        lib->release(inst);
        free(views);
        exact_buf_free(&ev);
    }}

    exact_buf ev; exact_buf_init(&ev);
    exact_val_w_list(&ev, 1u);
    exact_val_w_list(&ev, 5u);
    exact_val_w_f64(&ev, (double)EXACT_CALL);
    exact_val_w_f64(&ev, (double)(*cid)++);
    exact_val_w_cstr(&ev, "drainN");
    exact_val_w_list(&ev, 1u);
    exact_val_w_f64(&ev, (double)n);
    exact_val_w_list(&ev, 0u);
    exact_batch b = {{ {{ ev.data, ev.len }}, NULL, 0u }};
    exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
    if (lib->turn(inst, &b, &w) != 0) {{ fprintf(stderr, "drain turn failed\n"); exit(21); }}
    char ans[64] = {{0}};
    int got = find_answer(&w, ans, sizeof(ans));
    lib->release(inst);
    exact_buf_free(&ev);
    uint64_t t1 = now_ns();

    for (int i = 0; i < n; i++) free(payloads[i]);
    free(payloads);
    free(lens);

    char want[64];
    snprintf(want, sizeof(want), "ok:%d", n);
    if (!got || strcmp(ans, want) != 0) {{
        fprintf(stderr, "drain(%d) expected '%s', got '%s'\n", n, want, ans);
        exit(22);
    }}
    return (double)(t1 - t0) / 1e6;
}}

int main(void) {{
    void *h = dlopen("{lib_escaped}", RTLD_NOW | RTLD_NODELETE);
    if (!h) {{ fprintf(stderr, "dlopen: %s\n", dlerror()); return 1; }}
    exact_library_entry *entry = (exact_library_entry *)dlsym(h, "exact_library_alien");
    exact_platform plat = {{ NULL, NULL }};
    const exact_library *lib = entry(&plat);
    exact_host host = {{ 1u, NULL, noop_wake }};
    void *inst = lib->open(&host);
    if (!inst) return 2;

    uint64_t cid = 1;
    exact_buf ev; exact_buf_init(&ev);
    exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 5u);
    exact_val_w_f64(&ev, (double)EXACT_CALL); exact_val_w_f64(&ev, (double)cid++);
    exact_val_w_cstr(&ev, "openSock"); exact_val_w_list(&ev, 0u); exact_val_w_list(&ev, 0u);
    exact_batch b = {{ {{ ev.data, ev.len }}, NULL, 0u }};
    exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
    if (lib->turn(inst, &b, &w) != 0) return 3;
    double sid = find_ws_connect_sid(&w);
    lib->release(inst); exact_buf_free(&ev);
    if (sid <= 0) return 4;

    exact_buf_init(&ev);
    exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 4u);
    exact_val_w_f64(&ev, (double)EXACT_WS_OPENED); exact_val_w_f64(&ev, sid);
    exact_val_w_cstr(&ev, ""); exact_val_w_list(&ev, 0u);
    b.records.data = ev.data; b.records.length = ev.len;
    if (lib->turn(inst, &b, &w) != 0) return 5;
    lib->release(inst); exact_buf_free(&ev);

    /* Warm up GC/JIT paths. */
    (void)bench_queue(lib, inst, sid, 500, &cid);

    double t2k = bench_queue(lib, inst, sid, 2000, &cid);
    double t10k = bench_queue(lib, inst, sid, 10000, &cid);
    double r5 = t10k / (t2k > 0.01 ? t2k : 0.01);
    printf("queue_2k=%.2fms queue_10k=%.2fms ratio_5x=%.2f\n", t2k, t10k, r5);
    if (r5 > 12.0) {{
        fprintf(stderr, "QUADRATIC_QUEUE: 10k/2k ratio=%.2fx (t2k=%.2fms, t10k=%.2fms)\n", r5, t2k, t10k);
        lib->close(inst);
        return 30;
    }}

    double t100k = bench_queue(lib, inst, sid, 100000, &cid);
    double r10 = t100k / (t10k > 0.01 ? t10k : 0.01);
    printf("queue_100k=%.2fms ratio_10x=%.2f\n", t100k, r10);
    if (r10 > 18.0) {{
        fprintf(stderr, "NONLINEAR_100K: 100k/10k ratio=%.2fx (t10k=%.2fms, t100k=%.2fms)\n", r10, t10k, t100k);
        lib->close(inst);
        return 31;
    }}

    lib->close(inst);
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
        "item4 100k waiting message queue failed ({:?}):\nstdout: {stdout}\nstderr: {stderr}",
        out.status
    );
}

#[test]
fn item3_ws_failed_after_open_ends_readers_senders_and_closers() {
    if !crate::test_compiler(Language::Alien) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let string = b.primitive(exact_plan::TypeKind::String);
    b.source("openAndWaitAll", &[], string);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let app_aln = r#"(import exact_app)

(def exact-sources () -> str "openAndWaitAll")

(def open-and-wait-all () -> Task
  (task-do
    (sock <- (ws-connect "wss://chat.example.test/fail-after-open" nil nil))
    (res <- (task-join-all
              (list
                (task-catch (task-do (_ <- (ws-recv sock)) (task-ok "recv-ok"))
                            (lambda (e) (task-ok (cat "recv:" (AppError-code e)))))
                (task-catch (task-do (_ <- (ws-send-text sock "hi")) (task-ok "send-ok"))
                            (lambda (e) (task-ok (cat "send:" (AppError-code e)))))
                (task-catch (task-do (_ <- (ws-close sock 1000 "bye")) (task-ok "close-ok"))
                            (lambda (e) (task-ok (cat "close:" (AppError-code e))))))))
    (task-ok (cat (car res) "|" (car (cdr res)) "|" (car (cdr (cdr res)))))))
"#;
    let lib_path = build_alien_app(dir.path(), app_aln, &plans, false);
    let lib_escaped = lib_path.to_string_lossy().replace('\\', "\\\\");

    let driver = format!(
        r#"#include "exact_app.h"
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

static void noop_wake(void *c, uint64_t o) {{ (void)c; (void)o; }}

static double find_ws_connect_sid(const exact_batch *w) {{
    exact_val_r r = {{ w->records.data, w->records.length, 0 }};
    uint32_t bn = 0;
    if (!exact_val_r_list(&r, &bn)) return 0;
    for (uint32_t i = 0; i < bn; i++) {{
        uint32_t rn = 0; double k = 0, cid = 0, sid = 0;
        if (!exact_val_r_list(&r, &rn) || !exact_val_r_f64(&r, &k)) return 0;
        if ((int)k == EXACT_WS_CONNECT && rn >= 3u) {{
            exact_val_r_f64(&r, &cid); exact_val_r_f64(&r, &sid);
            return sid;
        }}
        for (uint32_t f = 1u; f < rn; f++) exact_val_r_skip(&r);
    }}
    return 0;
}}

static int find_answer(const exact_batch *w, char *buf, size_t cap) {{
    if (!w->records.data || !w->records.length) return 0;
    exact_val_r r = {{ w->records.data, w->records.length, 0 }};
    uint32_t bn = 0;
    if (!exact_val_r_list(&r, &bn)) return 0;
    for (uint32_t i = 0; i < bn; i++) {{
        uint32_t rn = 0; double k = 0;
        if (!exact_val_r_list(&r, &rn) || !exact_val_r_f64(&r, &k)) return 0;
        if ((int)k == EXACT_ANSWER && rn == 3u) {{
            double cid = 0; exact_str s = {{0}};
            exact_val_r_f64(&r, &cid); exact_val_r_str(&r, &s);
            size_t n = s.len < cap - 1 ? s.len : cap - 1;
            memcpy(buf, s.data, n); buf[n] = '\0';
            return 1;
        }}
        for (uint32_t f = 1u; f < rn; f++) exact_val_r_skip(&r);
    }}
    return 0;
}}

int main(void) {{
    void *h = dlopen("{lib_escaped}", RTLD_NOW | RTLD_NODELETE);
    if (!h) return 1;
    exact_library_entry *entry = (exact_library_entry *)dlsym(h, "exact_library_alien");
    exact_platform plat = {{ NULL, NULL }};
    const exact_library *lib = entry(&plat);
    exact_host host = {{ 1u, NULL, noop_wake }};
    void *inst = lib->open(&host);
    if (!inst) return 2;

    exact_buf ev; exact_buf_init(&ev);
    exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 5u);
    exact_val_w_f64(&ev, (double)EXACT_CALL); exact_val_w_f64(&ev, 1.0);
    exact_val_w_cstr(&ev, "openAndWaitAll"); exact_val_w_list(&ev, 0u); exact_val_w_list(&ev, 0u);
    exact_batch b = {{ {{ ev.data, ev.len }}, NULL, 0u }};
    exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
    if (lib->turn(inst, &b, &w) != 0) return 3;
    double sid = find_ws_connect_sid(&w);
    lib->release(inst); exact_buf_free(&ev);
    if (sid <= 0) return 4;

    /* Deliver WS_OPENED so recv/send/close all start waiting. */
    exact_buf_init(&ev);
    exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 4u);
    exact_val_w_f64(&ev, (double)EXACT_WS_OPENED); exact_val_w_f64(&ev, sid);
    exact_val_w_cstr(&ev, ""); exact_val_w_list(&ev, 0u);
    b.records.data = ev.data; b.records.length = ev.len;
    if (lib->turn(inst, &b, &w) != 0) return 5;
    lib->release(inst); exact_buf_free(&ev);

    /* Now deliver WS_FAILED after the socket opened (open-w is empty). */
    exact_buf_init(&ev);
    exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 6u);
    exact_val_w_f64(&ev, (double)EXACT_WS_FAILED); exact_val_w_f64(&ev, sid);
    exact_val_w_f64(&ev, (double)EXACT_NET_ERR_NO_CONNECTION);
    exact_val_w_cstr(&ev, "peer reset");
    exact_val_w_none(&ev);
    exact_val_w_list(&ev, 0u);
    b.records.data = ev.data; b.records.length = ev.len;
    if (lib->turn(inst, &b, &w) != 0) return 6;
    char ans[256] = {{0}};
    int got = find_answer(&w, ans, sizeof(ans));
    lib->release(inst); exact_buf_free(&ev);
    lib->close(inst);

    if (!got) {{
        fprintf(stderr, "WS_FAILED_DROPPED: openAndWaitAll never answered (readers/senders/closers hung forever)\n");
        return 10;
    }}
    if (strcmp(ans, "recv:E_SOCKET|send:E_SOCKET|close:E_SOCKET") != 0) {{
        fprintf(stderr, "unexpected answer: '%s'\n", ans);
        return 11;
    }}
    return 0;
}}
"#
    );

    let out = run_c_driver(dir.path(), &driver);
    assert!(
        out.status.success(),
        "item3 WS_FAILED after open failed ({:?}):\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn item2_http_send_error_and_multi_waiter_fifo_subs() {
    if !crate::test_compiler(Language::Alien) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let string = b.primitive(exact_plan::TypeKind::String);
    b.source("sendErr", &[], string);
    b.source("twoTransferReaders", &[], string);
    b.source("twoPkgReaders", &[], string);
    let plans = ContractPlans::from_plan(b.finish().unwrap());

    let app_aln = r#"(import exact_app)
(import exact_pv)

(def exact-sources () -> str "sendErr, twoTransferReaders, twoPkgReaders")

(def send-err () -> Task
  (task-catch
    (task-do
      (rep <- (http-send (http-get "https://api.example.test/unsent")))
      (task-ok (cat "reply:" (number-to-string (HttpReply-status rep)))))
    (lambda (e)
      (task-ok (cat (AppError-code e) ":" (net-error-kind-name (AppError-kind e)) ":" (AppError-message e))))))

(def two-transfer-readers () -> Task
  (task-do
    (sub <- (transfer-subscribe))
    (pair <- (task-join
               (task-do (ev <- (transfer-sub-next sub)) (task-ok (TransferEv-id ev)))
               (task-do (ev <- (transfer-sub-next sub)) (task-ok (TransferEv-id ev)))))
    (transfer-unsubscribe sub)
    (task-ok (cat (car pair) "|" (cdr pair)))))

(def two-pkg-readers () -> Task
  (with-pkg-sub (pkg-subscribe "@test/demo" "ev" (PvList nil) nil)
    (lambda (sub)
      (task-do
        (pair <- (task-join
                   (task-do (ev <- (pkg-sub-next sub))
                            (task-ok (match (PkgEvent-value ev) ((PvText s) s) (_ ""))))
                   (task-do (ev <- (pkg-sub-next sub))
                            (task-ok (match (PkgEvent-value ev) ((PvText s) s) (_ ""))))))
        (task-ok (cat (car pair) "|" (cdr pair)))))))
"#;
    let lib_path = build_alien_app(dir.path(), app_aln, &plans, false);
    let lib_escaped = lib_path.to_string_lossy().replace('\\', "\\\\");

    let driver = format!(
        r#"#include "exact_app.h"
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

static void noop_wake(void *c, uint64_t o) {{ (void)c; (void)o; }}

static double find_work_a2(const exact_batch *w, int want_kind) {{
    if (!w->records.data || !w->records.length) return 0;
    exact_val_r r = {{ w->records.data, w->records.length, 0 }};
    uint32_t bn = 0;
    if (!exact_val_r_list(&r, &bn)) return 0;
    for (uint32_t i = 0; i < bn; i++) {{
        uint32_t rn = 0; double k = 0, a1 = 0, a2 = 0;
        if (!exact_val_r_list(&r, &rn) || !exact_val_r_f64(&r, &k)) return 0;
        if ((int)k == want_kind && rn >= 3u) {{
            exact_val_r_f64(&r, &a1); exact_val_r_f64(&r, &a2);
            return a2;
        }}
        for (uint32_t f = 1u; f < rn; f++) exact_val_r_skip(&r);
    }}
    return 0;
}}

static int find_answer(const exact_batch *w, char *buf, size_t cap) {{
    if (!w->records.data || !w->records.length) return 0;
    exact_val_r r = {{ w->records.data, w->records.length, 0 }};
    uint32_t bn = 0;
    if (!exact_val_r_list(&r, &bn)) return 0;
    for (uint32_t i = 0; i < bn; i++) {{
        uint32_t rn = 0; double k = 0;
        if (!exact_val_r_list(&r, &rn) || !exact_val_r_f64(&r, &k)) return 0;
        if ((int)k == EXACT_ANSWER && rn == 3u) {{
            double cid = 0; exact_str s = {{0}};
            exact_val_r_f64(&r, &cid); exact_val_r_str(&r, &s);
            size_t n = s.len < cap - 1 ? s.len : cap - 1;
            memcpy(buf, s.data, n); buf[n] = '\0';
            return 1;
        }}
        for (uint32_t f = 1u; f < rn; f++) exact_val_r_skip(&r);
    }}
    return 0;
}}

int main(void) {{
    void *h = dlopen("{lib_escaped}", RTLD_NOW | RTLD_NODELETE);
    if (!h) return 1;
    exact_library_entry *entry = (exact_library_entry *)dlsym(h, "exact_library_alien");
    exact_platform plat = {{ NULL, NULL }};
    const exact_library *lib = entry(&plat);
    exact_host host = {{ 1u, NULL, noop_wake }};
    void *inst = lib->open(&host);
    if (!inst) return 2;
    char ans[256] = {{0}};

    /* 1. Plain http-send failing with NET_ERR_UNSENT returns AppError, not status 0 reply. */
    {{
        exact_buf ev; exact_buf_init(&ev);
        exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 5u);
        exact_val_w_f64(&ev, (double)EXACT_CALL); exact_val_w_f64(&ev, 1.0);
        exact_val_w_cstr(&ev, "sendErr"); exact_val_w_list(&ev, 0u); exact_val_w_list(&ev, 0u);
        exact_batch b = {{ {{ ev.data, ev.len }}, NULL, 0u }};
        exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
        if (lib->turn(inst, &b, &w) != 0) return 10;
        double req = find_work_a2(&w, EXACT_HTTP_OPEN);
        lib->release(inst); exact_buf_free(&ev);
        if (req <= 0) return 11;

        exact_buf_init(&ev);
        exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 4u);
        exact_val_w_f64(&ev, (double)EXACT_HTTP_FAILED); exact_val_w_f64(&ev, req);
        exact_val_w_f64(&ev, (double)EXACT_NET_ERR_UNSENT);
        exact_val_w_cstr(&ev, "never sent");
        b.records.data = ev.data; b.records.length = ev.len;
        if (lib->turn(inst, &b, &w) != 0) return 12;
        int got = find_answer(&w, ans, sizeof(ans));
        lib->release(inst); exact_buf_free(&ev);
        if (!got || strcmp(ans, "E_NETWORK:unsent:never sent") != 0) {{
            fprintf(stderr, "sendErr got '%s'\n", ans); return 13;
        }}
    }}

    /* 2. Two tasks reading one transfer subscription receive events in strict FIFO order. */
    {{
        exact_buf ev; exact_buf_init(&ev);
        exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 5u);
        exact_val_w_f64(&ev, (double)EXACT_CALL); exact_val_w_f64(&ev, 2.0);
        exact_val_w_cstr(&ev, "twoTransferReaders"); exact_val_w_list(&ev, 0u); exact_val_w_list(&ev, 0u);
        exact_batch b = {{ {{ ev.data, ev.len }}, NULL, 0u }};
        exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
        if (lib->turn(inst, &b, &w) != 0) return 20;
        lib->release(inst); exact_buf_free(&ev);

        exact_buf_init(&ev);
        exact_val_w_list(&ev, 2u);
        const char *ids[2] = {{ "t-first", "t-second" }};
        for (int i = 0; i < 2; i++) {{
            exact_val_w_list(&ev, 9u);
            exact_val_w_f64(&ev, (double)EXACT_TRANSFER_EVENT);
            exact_val_w_cstr(&ev, ids[i]);
            exact_val_w_f64(&ev, (double)EXACT_TRANSFER_EVENT_PROGRESS);
            exact_val_w_f64(&ev, (double)(i + 1));
            exact_val_w_none(&ev); exact_val_w_none(&ev); exact_val_w_none(&ev);
            exact_val_w_list(&ev, 0u); exact_val_w_none(&ev);
        }}
        b.records.data = ev.data; b.records.length = ev.len;
        if (lib->turn(inst, &b, &w) != 0) return 21;
        int got = find_answer(&w, ans, sizeof(ans));
        lib->release(inst); exact_buf_free(&ev);
        if (!got || strcmp(ans, "t-first|t-second") != 0) {{
            fprintf(stderr, "twoTransferReaders got '%s'\n", ans); return 22;
        }}
    }}

    /* 3. Two tasks reading one package subscription receive events in strict FIFO order. */
    {{
        exact_buf ev; exact_buf_init(&ev);
        exact_val_w_list(&ev, 1u); exact_val_w_list(&ev, 5u);
        exact_val_w_f64(&ev, (double)EXACT_CALL); exact_val_w_f64(&ev, 3.0);
        exact_val_w_cstr(&ev, "twoPkgReaders"); exact_val_w_list(&ev, 0u); exact_val_w_list(&ev, 0u);
        exact_batch b = {{ {{ ev.data, ev.len }}, NULL, 0u }};
        exact_batch w = {{ {{ NULL, 0u }}, NULL, 0u }};
        if (lib->turn(inst, &b, &w) != 0) return 30;
        double sub_id = find_work_a2(&w, EXACT_PACKAGE_SUBSCRIBE);
        lib->release(inst); exact_buf_free(&ev);
        if (sub_id <= 0) return 31;

        exact_buf_init(&ev);
        exact_val_w_list(&ev, 2u);
        const char *vals[2] = {{ "p-first", "p-second" }};
        for (int i = 0; i < 2; i++) {{
            exact_val_w_list(&ev, 7u);
            exact_val_w_f64(&ev, (double)EXACT_PACKAGE_EVENT);
            exact_val_w_f64(&ev, sub_id);
            exact_val_w_f64(&ev, (double)EXACT_PKG_EVENT_ITEM);
            exact_val_w_cstr(&ev, vals[i]);
            exact_val_w_list(&ev, 0u);
            exact_val_w_cstr(&ev, "");
            exact_val_w_cstr(&ev, "");
        }}
        b.records.data = ev.data; b.records.length = ev.len;
        if (lib->turn(inst, &b, &w) != 0) return 32;
        int got = find_answer(&w, ans, sizeof(ans));
        lib->release(inst); exact_buf_free(&ev);
        if (!got || strcmp(ans, "p-first|p-second") != 0) {{
            fprintf(stderr, "twoPkgReaders got '%s'\n", ans); return 33;
        }}
    }}

    lib->close(inst);
    return 0;
}}
"#
    );

    let out = run_c_driver(dir.path(), &driver);
    assert!(
        out.status.success(),
        "item2 http-send error / multi-waiter FIFO subs failed ({:?}):\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
