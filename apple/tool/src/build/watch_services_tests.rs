//! End-to-end watchOS Simulator tests and direct-vs-Exact measurements for all five Step 5d
//! services (`timers`, `life`, `secrets`, `files`, `background`) in Rust and C, including a
//! release build and P9 zero-byte verification (LLP 1279 step 5d).

use super::*;
use serde_json::json;
use std::fs;
use std::path::Path;

fn make_watch_sim(name: &str) -> String {
    let runtimes: Value = serde_json::from_str(
        &run("xcrun", &strings(&["simctl", "list", "runtimes", "-j"])).unwrap(),
    )
    .unwrap();
    let runtime = runtimes["runtimes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["isAvailable"].as_bool() == Some(true))
        .filter_map(|r| r["identifier"].as_str())
        .filter(|id| id.contains("watchOS"))
        .max()
        .expect("installed watchOS simulator runtime")
        .to_owned();
    let devices: Value = serde_json::from_str(
        &run("xcrun", &strings(&["simctl", "list", "devicetypes", "-j"])).unwrap(),
    )
    .unwrap();
    let devicetype = devices["devicetypes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["identifier"].as_str())
        .find(|id| id.contains("Apple-Watch"))
        .expect("installed Apple Watch device type")
        .to_owned();
    let udid = run(
        "xcrun",
        &strings(&["simctl", "create", name, &devicetype, &runtime]),
    )
    .unwrap()
    .trim()
    .to_owned();
    run("xcrun", &strings(&["simctl", "boot", &udid])).unwrap();
    run("xcrun", &strings(&["simctl", "bootstatus", &udid])).unwrap();
    udid
}

struct TempWatchSim(String);

impl Drop for TempWatchSim {
    fn drop(&mut self) {
        let _ = run("xcrun", &strings(&["simctl", "shutdown", &self.0]));
        let _ = run("xcrun", &strings(&["simctl", "delete", &self.0]));
    }
}

#[test]
fn watch_services_p9_zero_bytes_when_unused_and_grant_checks() {
    // 1. Minimal watch app without any service has `services.any() == false`.
    let plain_dir = tempfile::tempdir().unwrap();
    let plain = plain_dir.path();
    fs::write(
        plain.join("app.json"),
        json!({
            "app": {"id": "org.example.watchplain", "name": "WatchPlain"},
            "watch": {"component": "Wrist", "source": "watch.contract"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        plain.join("watch.contract"),
        "component Wrist:\n  resource g = hello() as shape string\n  view:\n    text g\n",
    )
    .unwrap();
    fs::write(
        plain.join("app.rs"),
        r#"use exact_app::Error;
exact_app::export!(App: hello);
#[derive(Default)]
struct App;
impl App {
    async fn hello(&self) -> Result<String, Error> { Ok("hi".into()) }
}
"#,
    )
    .unwrap();
    let manifest = contract::Manifest::read(plain).unwrap();
    let entry = manifest.watch().unwrap().unwrap();
    let product = plan(plain, &entry, true).unwrap();
    assert!(product.app_code);
    assert!(
        !product.services.any(),
        "unused watch app must link zero services"
    );

    // 2. Missing secret.keep grant is refused before Cargo compiles.
    let bad_dir = tempfile::tempdir().unwrap();
    let bad = bad_dir.path();
    fs::write(
        bad.join("app.json"),
        json!({
            "app": {"id": "org.example.watchbad", "name": "WatchBad"},
            "watch": {"component": "Wrist", "source": "watch.contract"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        bad.join("watch.contract"),
        "component Wrist:\n  resource g = check() as shape string\n  view:\n    text g\n",
    )
    .unwrap();
    fs::write(
        bad.join("app.rs"),
        r#"use exact_app::{secrets, Error};
exact_app::export!(App: check);
#[derive(Default)]
struct App;
impl App {
    async fn check(&self) -> Result<String, Error> {
        let _ = secrets::read("token").await?;
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    let bad_manifest = contract::Manifest::read(bad).unwrap();
    let bad_entry = bad_manifest.watch().unwrap().unwrap();
    let err = plan(bad, &bad_entry, true)
        .err()
        .expect("missing secret.keep must fail");
    assert!(err.to_string().contains("secret.keep"), "{err}");

    // 3. Timers-only watch app enables ONLY timers (not life/secrets/files/background).
    let t_dir = tempfile::tempdir().unwrap();
    let t = t_dir.path();
    fs::write(
        t.join("app.json"),
        json!({
            "app": {"id": "org.example.watchtimer", "name": "WatchTimer"},
            "watch": {"component": "Wrist", "source": "watch.contract"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        t.join("watch.contract"),
        "component Wrist:\n  resource g = wait() as shape string\n  view:\n    text g\n",
    )
    .unwrap();
    fs::write(
        t.join("app.rs"),
        r#"use exact_app::{sleep, Error};
use std::time::Duration;
exact_app::export!(App: wait);
#[derive(Default)]
struct App;
impl App {
    async fn wait(&self) -> Result<String, Error> {
        sleep(Duration::from_millis(5)).await;
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    let t_manifest = contract::Manifest::read(t).unwrap();
    let t_entry = t_manifest.watch().unwrap().unwrap();
    let t_product = plan(t, &t_entry, true).unwrap();
    assert!(t_product.services.timers);
    assert!(!t_product.services.life);
    assert!(!t_product.services.secrets);
    assert!(!t_product.services.files);
    assert!(!t_product.services.background);
}

const WATCH_SERVICES_RS_CONTRACT: &str = r#"component WatchSvc:
  resource t = runTimers() as shape string else empty()
  resource l = runLife() as shape string else empty()
  resource s = runSecrets() as shape string else empty()
  resource f = runFiles() as shape string else empty()
  resource b = runBackground() as shape string else empty()
  resource bg = readBgStatus() as shape string else empty()
  mutation benchOut as shape string
  mutation bgOut as shape string
  derive benchText = match benchOut { case some(v) => v, case none => "" }
  action runBenchAction:
    send benchOut = runBench()
  action runBgTickAction:
    send bgOut = bgTick()
  view:
    column gap=4:
      text t
      text l
      text s
      text f
      text b
      text bg
      text benchText
      button "Bench" press=runBenchAction
"#;

const WATCH_SERVICES_C_CONTRACT: &str = r#"component WatchSvc:
  resource t = runTimers() as shape string else empty()
  resource l = runLife() as shape string else empty()
  resource s = runSecrets() as shape string else empty()
  resource f = runFiles() as shape string else empty()
  resource b = runBackground() as shape string else empty()
  resource bg = readBgStatus() as shape string else empty()
  mutation bgOut as shape string
  action runBgTickAction:
    send bgOut = bgTick()
  view:
    column gap=4:
      text t
      text l
      text s
      text f
      text b
      text bg
"#;

const WATCH_SERVICES_RS: &str = r#"use exact_app::{background, blocking, files, life, now_ms, random_bytes, secrets, sleep, timeout, Error, Instant};
use std::time::Duration;

exact_app::export!(WatchSvcApp: runTimers, runLife, runSecrets, runFiles, runBackground, readBgStatus, bgTick, runBench);

#[derive(Default)]
struct WatchSvcApp;

impl WatchSvcApp {
    async fn run_timers(&self) -> Result<String, Error> {
        let t0 = Instant::now();
        sleep(Duration::from_millis(12)).await;
        let elapsed = t0.elapsed();
        let timed_out = timeout(Duration::from_millis(5), sleep(Duration::from_secs(5))).await.is_err();
        let a = random_bytes(16);
        let b = random_bytes(16);
        let now_ok = now_ms() > 1_700_000_000_000;
        Ok(format!("TIMERS:{}:{}:{}:{}", elapsed >= Duration::from_millis(10), timed_out, a != b, now_ok))
    }

    async fn run_life(&self) -> Result<String, Error> {
        let mut stream = exact_app::life();
        let st = match life::state() {
            life::State::Foreground => "fg",
            life::State::Background => "bg",
        };
        let task = life::begin_background_task("watch-flush").await?;
        let task_ok = task.id() > 0;
        task.end();
        let ev1 = timeout(Duration::from_secs(2), stream.next()).await.ok().flatten();
        let ev2 = timeout(Duration::from_secs(2), stream.next()).await.ok().flatten();
        let ev3 = timeout(Duration::from_secs(2), stream.next()).await.ok().flatten();
        Ok(format!("LIFE:{st}:{task_ok}:{ev1:?}:{ev2:?}:{ev3:?}"))
    }

    async fn run_secrets(&self) -> Result<String, Error> {
        let big = vec![b'W'; 72 * 1024];
        secrets::write("token", &big).await?;
        let got = secrets::read("token").await?.unwrap_or_default();
        secrets::delete("token").await?;
        let gone = secrets::read("token").await?.is_none();
        let denied = matches!(secrets::read("ungranted").await, Err(e) if e.code == "E_DENIED");
        let kopts = secrets::keys::KeyOptions::new();
        let k1 = secrets::keys::make("hw_key", &kopts).await?;
        let k2 = secrets::keys::make("hw_peer", &kopts).await?;
        let sig = secrets::keys::sign("hw_key", b"watch-challenge", &kopts).await?;
        let s1 = secrets::keys::agree("hw_key", &k2.public_key, &kopts).await?;
        let s2 = secrets::keys::agree("hw_peer", &k1.public_key, &kopts).await?;
        secrets::keys::delete("hw_key", &kopts).await?;
        let k_gone = secrets::keys::public_key("hw_key").await?.is_none();
        Ok(format!(
            "SECRETS:big={}:gone={gone}:denied={denied}:pub={}:sig={}:ecdh={}:kgone={k_gone}",
            got.len(),
            k1.public_key.len(),
            !sig.is_empty(),
            s1 == s2 && s1.len() == 32
        ))
    }

    async fn run_files(&self) -> Result<String, Error> {
        let dirs = files::dirs().await?;
        let asset = files::asset_string("watch-probe.txt").await?;
        files::private::write("notes/hello.txt", b"watch-files").await?;
        let rd = files::private::read_string("notes/hello.txt").await?.unwrap_or_default();
        let list = files::private::list("notes").await?.join(",");
        files::private::remove("notes/hello.txt").await?;
        let mut watcher = files::watch(&dirs.data, true).await?;
        let nested_dir = dirs.data.join("sub-b20");
        let nested_file = nested_dir.join("watch-ev.txt");
        blocking(move || {
            std::fs::create_dir_all(&nested_dir)?;
            std::thread::sleep(Duration::from_millis(80));
            std::fs::write(&nested_file, b"ping")
        })
        .await
        .map_err(|e| Error::code("E_THREAD", e.to_string()))?
        .map_err(|e| Error::code("E_IO", e.to_string()))?;
        let mut saw_nested = false;
        for _ in 0..8 {
            let Some(ev) = timeout(Duration::from_secs(2), watcher.next()).await.ok().flatten() else {
                break;
            };
            if ev.path.to_string_lossy().contains("sub-b20") {
                saw_nested = true;
                break;
            }
        }
        let watched = saw_nested;
        let pick_unsup = matches!(files::pick(&files::PickOptions::default()).await, Err(e) if e.code == "E_UNSUPPORTED");
        Ok(format!("FILES:asset={asset}:rd={rd}:list={list}:watch={watched}:pick_unsup={pick_unsup}"))
    }

    async fn run_background(&self) -> Result<String, Error> {
        let avail = background::availability().await?;
        let spec = background::TaskSpec::refresh("bgTick")
            .earliest(Duration::from_secs(60))
            .requires_network(true);
        background::register("sync", &spec).await?;
        background::request("sync", &background::RequestSpec::default()).await?;
        background::unregister("sync").await?;
        Ok(format!("BG:{}", avail.lifetime))
    }

    async fn read_bg_status(&self) -> Result<String, Error> {
        Ok(files::private::read_string("bg-status.txt").await?.unwrap_or_else(|| "pending".into()))
    }

    async fn bg_tick(&self) -> Result<String, Error> {
        files::private::write("bg-status.txt", b"watch-bg-done").await?;
        Ok("done".into())
    }

    async fn run_bench(&self) -> Result<String, Error> {
        let mut timer_samples = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            sleep(Duration::from_millis(5)).await;
            timer_samples.push(t0.elapsed().as_micros() as u64);
        }
        timer_samples.sort_unstable();
        let t_med = timer_samples[timer_samples.len() / 2];

        let val = vec![b'S'; 1024];
        let mut sec_samples = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            secrets::write("token", &val).await?;
            let got = secrets::read("token").await?.unwrap_or_default();
            assert_eq!(got.len(), 1024);
            sec_samples.push(t0.elapsed().as_micros() as u64);
        }
        secrets::delete("token").await?;
        sec_samples.sort_unstable();
        let s_med = sec_samples[sec_samples.len() / 2];

        let payload = vec![b'F'; 4096];
        let mut file_samples = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            files::private::write("bench.bin", &payload).await?;
            let got = files::private::read("bench.bin").await?.unwrap_or_default();
            assert_eq!(got.len(), 4096);
            file_samples.push(t0.elapsed().as_micros() as u64);
        }
        let _ = files::private::remove("bench.bin").await;
        file_samples.sort_unstable();
        let f_med = file_samples[file_samples.len() / 2];

        let mut life_samples = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            let task = life::begin_background_task("bench").await?;
            task.end();
            life_samples.push(t0.elapsed().as_micros() as u64);
        }
        life_samples.sort_unstable();
        let l_med = life_samples[life_samples.len() / 2];

        let spec = background::TaskSpec::refresh("bgTick").earliest(Duration::from_secs(120));
        let mut bg_samples = Vec::with_capacity(10);
        for _ in 0..10 {
            let t0 = Instant::now();
            background::register("bench_sync", &spec).await?;
            background::unregister("bench_sync").await?;
            bg_samples.push(t0.elapsed().as_micros() as u64);
        }
        bg_samples.sort_unstable();
        let b_med = bg_samples[bg_samples.len() / 2];

        Ok(format!(
            "BENCH:exact_timer_us={t_med} exact_secret_us={s_med} exact_file_us={f_med} exact_life_us={l_med} exact_bg_us={b_med}"
        ))
    }
}
"#;

const WATCH_SERVICES_C: &str = r#"#include "exact_types.h"

typedef struct { int unused; } WatchCApp;
typedef struct { int step; uint8_t pub1[65], pub2[65], s1[32]; size_t p1, p2, s1l; char lt[32]; size_t ltl; } Ctx;
static void free_ctx(void *p) { free(p); }

static void on_timer(exact_call *call, uint64_t tid, void *ud) {
    (void)tid; (void)ud;
    exact_clock_sample c = exact_clock(exact_call_runtime(call));
    exact_answer_runTimers(call, exact_str_from_cstr(c.wall_secs > 1700000000.0 ? "C_TIMERS_OK" : "C_TIMERS_BAD"));
}
static void runTimers(WatchCApp *app, exact_call *call) {
    (void)app;
    exact_timer_set(call, 10u, on_timer, NULL, NULL);
}

static void on_life_task(exact_call *call, const exact_svc_reply *rep, void *ud) {
    (void)ud;
    if (rep->ok && rep->task_id > 0) {
        exact_life_end_task(exact_call_runtime(call), rep->task_id);
        exact_answer_runLife(call, exact_str_lit("C_LIFE_OK"));
    } else {
        exact_fail_str(call, rep->code, rep->message);
    }
}
static void runLife(WatchCApp *app, exact_call *call) {
    (void)app;
    exact_life_begin_task(call, "c-flush", on_life_task, NULL, NULL);
}

static void on_sec(exact_call *call, const exact_svc_reply *rep, void *ud) {
    Ctx *ctx = (Ctx *)ud;
    if (ctx->step == 3) {
        bool denied = !rep->ok && exact_str_eq_cstr(rep->code, "E_DENIED");
        if (!denied) { free(ctx); exact_answer_runSecrets(call, exact_str_lit("C_SEC_BAD_DENY")); return; }
        ctx->step = 4;
        exact_secret_send(call, EXACT_SECRET_KEY_MAKE, "hw_key", NULL, 0, NULL, 0, on_sec, free_ctx, ctx);
        return;
    }
    if (!rep->ok) { free(ctx); exact_fail_str(call, rep->code, rep->message); return; }
    if (ctx->step == 1) {
        ctx->step = 2;
        exact_secret_send(call, EXACT_SECRET_READ, "token", NULL, 0, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 2) {
        if (rep->data.length != 72u * 1024u) { free(ctx); exact_answer_runSecrets(call, exact_str_lit("C_SEC_BAD_LEN")); return; }
        ctx->step = 3;
        exact_secret_send(call, EXACT_SECRET_READ, "ungranted", NULL, 0, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 4) {
        ctx->p1 = rep->data.length <= 65u ? rep->data.length : 0u;
        if (ctx->p1) memcpy(ctx->pub1, rep->data.data, ctx->p1);
        ctx->step = 5;
        exact_secret_send(call, EXACT_SECRET_KEY_MAKE, "hw_peer", NULL, 0, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 5) {
        ctx->p2 = rep->data.length <= 65u ? rep->data.length : 0u;
        if (ctx->p2) memcpy(ctx->pub2, rep->data.data, ctx->p2);
        ctx->step = 6;
        exact_secret_send(call, EXACT_SECRET_KEY_SIGN, "hw_key", (const uint8_t *)"hi", 2u, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 6) {
        ctx->step = 7;
        exact_secret_send(call, EXACT_SECRET_KEY_AGREE, "hw_key", ctx->pub2, ctx->p2, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 7) {
        ctx->s1l = rep->data.length <= 32u ? rep->data.length : 0u;
        if (ctx->s1l) memcpy(ctx->s1, rep->data.data, ctx->s1l);
        ctx->step = 8;
        exact_secret_send(call, EXACT_SECRET_KEY_AGREE, "hw_peer", ctx->pub1, ctx->p1, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 8) {
        bool ok = ctx->p1 == 65u && ctx->s1l == 32u && rep->data.length == 32u && memcmp(ctx->s1, rep->data.data, 32u) == 0;
        ctx->step = ok ? 9 : 99;
        exact_secret_send(call, EXACT_SECRET_KEY_DELETE, "hw_key", NULL, 0, NULL, 0, on_sec, free_ctx, ctx);
    } else if (ctx->step == 9) {
        free(ctx);
        exact_answer_runSecrets(call, exact_str_lit("C_SECRETS_OK"));
    } else {
        free(ctx);
        exact_answer_runSecrets(call, exact_str_lit("C_SECRETS_BAD"));
    }
}
static void runSecrets(WatchCApp *app, exact_call *call) {
    (void)app;
    Ctx *ctx = (Ctx *)calloc(1, sizeof(Ctx));
    ctx->step = 1;
    uint8_t *big = (uint8_t *)malloc(72u * 1024u);
    memset(big, 'C', 72u * 1024u);
    exact_secret_send(call, EXACT_SECRET_WRITE, "token", big, 72u * 1024u, NULL, 0, on_sec, free_ctx, ctx);
    free(big);
}

static void on_file(exact_call *call, const exact_svc_reply *rep, void *ud) {
    Ctx *ctx = (Ctx *)ud;
    if (ctx->step == 4) {
        bool unsup = !rep->ok && exact_str_eq_cstr(rep->code, "E_UNSUPPORTED");
        free(ctx);
        exact_answer_runFiles(call, exact_str_from_cstr(unsup ? "C_FILES_OK" : "C_FILES_BAD_PICK"));
        return;
    }
    if (!rep->ok) { free(ctx); exact_fail_str(call, rep->code, rep->message); return; }
    if (ctx->step == 1) {
        ctx->step = 2;
        exact_file_send(call, EXACT_FILE_PRIVATE_READ, "c-notes/a.txt", NULL, 0, NULL, 0, on_file, free_ctx, ctx);
    } else if (ctx->step == 2) {
        bool ok = rep->has_data && rep->data.length == 6u && memcmp(rep->data.data, "c-data", 6u) == 0;
        if (!ok) { free(ctx); exact_answer_runFiles(call, exact_str_lit("C_FILES_BAD_RD")); return; }
        ctx->step = 3;
        exact_file_send(call, EXACT_FILE_ASSET, "watch-probe.txt", NULL, 0, NULL, 0, on_file, free_ctx, ctx);
    } else if (ctx->step == 3) {
        bool ok = rep->has_data && rep->data.length == 14u && memcmp(rep->data.data, "watch-asset-ok", 14u) == 0;
        if (!ok) { free(ctx); exact_answer_runFiles(call, exact_str_lit("C_FILES_BAD_ASSET")); return; }
        ctx->step = 4;
        exact_file_send(call, EXACT_FILE_PICK, "", NULL, 0, NULL, 0, on_file, free_ctx, ctx);
    }
}
static void runFiles(WatchCApp *app, exact_call *call) {
    (void)app;
    Ctx *ctx = (Ctx *)calloc(1, sizeof(Ctx));
    ctx->step = 1;
    exact_file_send(call, EXACT_FILE_PRIVATE_WRITE, "c-notes/a.txt", (const uint8_t *)"c-data", 6u, NULL, 0, on_file, free_ctx, ctx);
}

static void on_bg(exact_call *call, const exact_svc_reply *rep, void *ud) {
    Ctx *ctx = (Ctx *)ud;
    if (!rep->ok) { free(ctx); exact_fail_str(call, rep->code, rep->message); return; }
    if (ctx->step == 1) {
        exact_val_r r = { rep->meta.data, rep->meta.length, 0 };
        uint32_t n = 0; exact_str lt = { "", 0 };
        if (exact_val_r_list(&r, &n) && n >= 1u) (void)exact_val_r_str(&r, &lt);
        ctx->ltl = lt.len < sizeof(ctx->lt) ? lt.len : sizeof(ctx->lt) - 1u;
        if (ctx->ltl) memcpy(ctx->lt, lt.data, ctx->ltl);
        exact_buf extra; exact_buf_init(&extra);
        exact_val_w_list(&extra, 5u);
        exact_val_w_cstr(&extra, "refresh");
        exact_val_w_cstr(&extra, "bgTick");
        exact_val_w_some(&extra); exact_val_w_f64(&extra, 60000.0);
        exact_val_w_bool(&extra, true); exact_val_w_bool(&extra, false);
        ctx->step = 2;
        exact_bg_send(call, EXACT_BG_REGISTER, "csync", extra.data, extra.len, on_bg, free_ctx, ctx);
        exact_buf_free(&extra);
    } else if (ctx->step == 2) {
        ctx->step = 3;
        exact_bg_send(call, EXACT_BG_UNREGISTER, "csync", NULL, 0, on_bg, free_ctx, ctx);
    } else {
        char out[48]; memcpy(out, "C_BG:", 5u); memcpy(out + 5u, ctx->lt, ctx->ltl);
        exact_str s = { out, 5u + ctx->ltl };
        free(ctx);
        exact_answer_runBackground(call, s);
    }
}
static void runBackground(WatchCApp *app, exact_call *call) {
    (void)app;
    Ctx *ctx = (Ctx *)calloc(1, sizeof(Ctx));
    ctx->step = 1;
    exact_bg_send(call, EXACT_BG_AVAILABILITY, "", NULL, 0, on_bg, free_ctx, ctx);
}

static void on_read_bg(exact_call *call, const exact_svc_reply *rep, void *ud) {
    (void)ud;
    if (rep->ok && rep->has_data && rep->data.length > 0) {
        exact_str s = { (const char *)rep->data.data, rep->data.length };
        exact_answer_readBgStatus(call, s);
    } else {
        exact_answer_readBgStatus(call, exact_str_lit("pending"));
    }
}
static void readBgStatus(WatchCApp *app, exact_call *call) {
    (void)app;
    exact_file_send(call, EXACT_FILE_PRIVATE_READ, "bg-status.txt", NULL, 0, NULL, 0, on_read_bg, NULL, NULL);
}

static void on_bg_tick(exact_call *call, const exact_svc_reply *rep, void *ud) {
    (void)ud;
    if (!rep->ok) { exact_fail_str(call, rep->code, rep->message); return; }
    exact_answer_bgTick(call, exact_str_lit("done"));
}
static void bgTick(WatchCApp *app, exact_call *call) {
    (void)app;
    exact_file_send(call, EXACT_FILE_PRIVATE_WRITE, "bg-status.txt", (const uint8_t *)"c-watch-bg-done", 15u, NULL, 0, on_bg_tick, NULL, NULL);
}

EXACT_EXPORT(WatchCApp, runTimers, runLife, runSecrets, runFiles, runBackground, readBgStatus, bgTick);
"#;

fn build_watch_bundle_mode(
    app: &Path,
    id: &str,
    name: &str,
    release: bool,
    out: &Path,
) -> (PathBuf, Product, contract::Manifest) {
    let manifest = contract::Manifest::read(app).unwrap();
    let entry = manifest.watch().unwrap().unwrap();
    let product = plan(app, &entry, !release).unwrap();
    let mut phone = PlistOptions::minimal(id, name);
    phone.executable_name = name.into();
    require_target(true).unwrap();
    let out = std::path::absolute(out).unwrap();
    let watch = Watch {
        entry: &entry,
        product: &product,
        phone: &phone,
        entitlements: None,
        simulator: true,
        release,
        manifest: &manifest,
        app_dir: Some(app),
        artwork: false,
    };
    let bundle = out.join("Watch.app");
    if bundle.exists() {
        fs::remove_dir_all(&bundle).unwrap();
    }
    watch.build(&bundle, &out.join("work"), &out).unwrap();
    (bundle, product, manifest)
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "boots a watchOS Simulator, builds release Rust + C Watch apps with all 5 services, runs live probes and direct benchmarks, and deletes the Simulator"]
fn watch_simulator_runs_all_five_services_rust_c_release_and_benchmarks() {
    let sim = TempWatchSim(make_watch_sim("exact-step5d-watch-services"));
    let udid = sim.0.clone();
    let plat = platform(true);
    let sdk = sdk_tool("xcrun", &strings(&["--sdk", plat.sdk, "--show-sdk-path"])).unwrap();
    let triple = format!("arm64-apple-watchos{MINIMUM_OS}{}", plat.suffix);

    // 1. P9 baseline: build a release Watch app WITHOUT services and check binary size + symbols.
    let plain_dir = tempfile::tempdir().unwrap();
    fs::write(
        plain_dir.path().join("app.json"),
        json!({
            "app": {"id": "org.example.watchp9", "name": "WatchP9"},
            "watch": {"component": "Wrist", "source": "watch.contract"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        plain_dir.path().join("watch.contract"),
        "component Wrist:\n  resource g = hello() as shape string\n  view:\n    text g\n",
    )
    .unwrap();
    fs::write(
        plain_dir.path().join("app.contract"),
        "component App:\n  resource g = hello() as shape string\n  view:\n    text g\n",
    )
    .unwrap();
    fs::write(
        plain_dir.path().join("app.rs"),
        "use exact_app::Error;\nexact_app::export!(App: hello);\n#[derive(Default)] struct App;\nimpl App { async fn hello(&self) -> Result<String, Error> { Ok(\"ok\".into()) } }\n",
    )
    .unwrap();
    let plain_out = plain_dir.path().join("out");
    let (plain_bundle, plain_prod, _) = build_watch_bundle_mode(
        plain_dir.path(),
        "org.example.watchp9",
        "WatchP9",
        true,
        &plain_out,
    );
    assert!(!plain_prod.services.any());
    let plain_exe = plain_bundle.join("WatchP9");
    let plain_bytes = fs::metadata(&plain_exe).unwrap().len();
    let plain_syms = run("xcrun", &["nm".into(), plain_exe.display().to_string()]).unwrap();
    assert!(
        !plain_syms.contains("exact_library_services_install"),
        "plain Watch app must not link library services"
    );
    println!("[WATCH_P9] plain_release_exe_bytes={plain_bytes} services_linked=false");

    // 2. Rust Watch app (RELEASE build) exercising all 5 services + direct benchmarks.
    let rs_dir = tempfile::tempdir().unwrap();
    let rs_app = rs_dir.path();
    fs::create_dir_all(rs_app.join("assets")).unwrap();
    fs::write(rs_app.join("assets/watch-probe.txt"), "watch-asset-ok").unwrap();
    fs::write(
        rs_app.join("app.json"),
        json!({
            "app": {"id": "org.example.watchsvcrs", "name": "WatchSvcRs"},
            "grants": [
                "secret.keep token",
                "secret.keep hw_key",
                "secret.keep hw_peer",
                "background.sync"
            ],
            "background_tasks": [
                { "id": "sync", "kind": "refresh", "handler": "bgTick" }
            ],
            "watch": {"component": "WatchSvc", "source": "watch.contract"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(rs_app.join("watch.contract"), WATCH_SERVICES_RS_CONTRACT).unwrap();
    fs::write(rs_app.join("app.contract"), WATCH_SERVICES_RS_CONTRACT).unwrap();
    fs::write(rs_app.join("app.rs"), WATCH_SERVICES_RS).unwrap();

    let rs_out = rs_app.join("out");
    let (rs_bundle, rs_prod, _) = build_watch_bundle_mode(
        rs_app,
        "org.example.watchsvcrs",
        "WatchSvcRs",
        true,
        &rs_out,
    );
    assert!(
        rs_prod.services.timers
            && rs_prod.services.life
            && rs_prod.services.secrets
            && rs_prod.services.files
            && rs_prod.services.background
    );
    assert!(rs_bundle.join("assets/watch-probe.txt").is_file());
    run(
        "/usr/bin/codesign",
        &strings(&[
            "--verify",
            "--deep",
            "--strict",
            rs_bundle.to_str().unwrap(),
        ]),
    )
    .unwrap();
    let rs_exe_bytes = fs::metadata(rs_bundle.join("WatchSvcRs")).unwrap().len();
    println!("[WATCH_RELEASE] rust_watch_release_exe_bytes={rs_exe_bytes}");

    // Install and launch the release Watch.app bundle on the Watch Simulator.
    run(
        "xcrun",
        &strings(&["simctl", "install", &udid, rs_bundle.to_str().unwrap()]),
    )
    .unwrap();
    let launch_out = run(
        "xcrun",
        &strings(&[
            "simctl",
            "launch",
            &udid,
            "org.example.watchsvcrs.watchkitapp",
        ]),
    )
    .unwrap();
    println!("[WATCH_RELEASE] launched bundle: {}", launch_out.trim());
    let _ = run(
        "xcrun",
        &strings(&[
            "simctl",
            "terminate",
            &udid,
            "org.example.watchsvcrs.watchkitapp",
        ]),
    );

    // Run live WatchDriver + LibraryServices + WKApplicationDelegate + headless bgTick + direct benchmarks
    // linked against the exact RELEASE AppCode.o inside the Watch Simulator.
    let rs_work = rs_out.join("work");
    let rs_probe_src = rs_work.join("WatchSvcProbe.swift");
    fs::write(
        &rs_probe_src,
        format!(
            r#"import Foundation
import Security
import WatchKit
import Darwin

func directTimerMedianUs() -> UInt64 {{
  let kq = kqueue()
  defer {{ close(kq) }}
  var samples: [UInt64] = []
  for i in 0..<20 {{
    let t0 = DispatchTime.now().uptimeNanoseconds
    var ev = kevent(ident: UInt(i + 1), filter: Int16(EVFILT_TIMER), flags: UInt16(EV_ADD | EV_ONESHOT), fflags: UInt32(NOTE_CRITICAL | NOTE_USECONDS), data: 5_000, udata: nil)
    var out = kevent()
    _ = kevent(kq, &ev, 1, &out, 1, nil)
    samples.append((DispatchTime.now().uptimeNanoseconds - t0) / 1000)
  }}
  samples.sort()
  return samples[samples.count / 2]
}}

func directKeychainMedianUs() -> UInt64 {{
  let payload = Data(repeating: 0x53, count: 1024)
  let base: [String: Any] = [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: "org.example.watchsvcrs.direct",
    kSecAttrAccount as String: "bench",
  ]
  SecItemDelete(base as CFDictionary)
  var samples: [UInt64] = []
  for _ in 0..<20 {{
    let t0 = DispatchTime.now().uptimeNanoseconds
    SecItemDelete(base as CFDictionary)
    var add = base
    add[kSecValueData as String] = payload
    let st1 = SecItemAdd(add as CFDictionary, nil)
    assert(st1 == errSecSuccess)
    var read = base
    read[kSecReturnData as String] = true
    var item: CFTypeRef?
    let st2 = SecItemCopyMatching(read as CFDictionary, &item)
    assert(st2 == errSecSuccess && (item as? Data)?.count == 1024)
    samples.append((DispatchTime.now().uptimeNanoseconds - t0) / 1000)
  }}
  SecItemDelete(base as CFDictionary)
  samples.sort()
  return samples[samples.count / 2]
}}

func directFileMedianUs() -> UInt64 {{
  let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
  try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
  let file = dir.appendingPathComponent("direct-bench.bin")
  let payload = Data(repeating: 0x46, count: 4096)
  var samples: [UInt64] = []
  for _ in 0..<20 {{
    let t0 = DispatchTime.now().uptimeNanoseconds
    try! payload.write(to: file, options: .atomic)
    let got = try! Data(contentsOf: file)
    assert(got.count == 4096)
    samples.append((DispatchTime.now().uptimeNanoseconds - t0) / 1000)
  }}
  try? FileManager.default.removeItem(at: file)
  samples.sort()
  return samples[samples.count / 2]
}}

func directLifeMedianUs() -> UInt64 {{
  var samples: [UInt64] = []
  for _ in 0..<20 {{
    let sem = DispatchSemaphore(value: 0)
    let t0 = DispatchTime.now().uptimeNanoseconds
    ProcessInfo.processInfo.performExpiringActivity(withReason: "direct-bench") {{ _ in
      sem.signal()
    }}
    _ = sem.wait(timeout: .now() + .seconds(2))
    samples.append((DispatchTime.now().uptimeNanoseconds - t0) / 1000)
  }}
  samples.sort()
  return samples[samples.count / 2]
}}

func directBgMedianUs() -> UInt64 {{
  let key = "exact.watch.bg.direct.bench"
  var samples: [UInt64] = []
  for _ in 0..<10 {{
    let t0 = DispatchTime.now().uptimeNanoseconds
    UserDefaults.standard.set(["sync": "bgTick"], forKey: key)
    UserDefaults.standard.removeObject(forKey: key)
    samples.append((DispatchTime.now().uptimeNanoseconds - t0) / 1000)
  }}
  samples.sort()
  return samples[samples.count / 2]
}}

final class ProbeDelegate: ExactWatchServicesDelegate, @unchecked Sendable {{
  var host: ExactLibraryServicesHost?
  func attachServicesHost(_ host: ExactLibraryServicesHost) {{ self.host = host }}
}}

@main struct WatchSvcProbe {{
  @MainActor static func main() async throws {{
    // Copy assets beside probe executable so Bundle.main/assets resolves identically to Watch.app.
    let planURL = URL(fileURLWithPath: {:?})
    let probeDel = ProbeDelegate()
    let driver = WatchDriver(
      plan: planURL, measure: measureText,
      size: WatchSize(width: 198, height: 242, font: 17),
      servicesDelegate: probeDel)
    var frame = driver.initial!
    let stream = AsyncStream<Void> {{ cont in
      driver.onWake {{ cont.yield(()) }}
      Task.detached {{
        for _ in 0..<40 {{
          try? await Task.sleep(nanoseconds: 150_000_000)
          cont.yield(())
        }}
        cont.finish()
      }}
    }}
    func ackAll() async throws {{
      while let next = try await driver.send(.shown(frame.ack)) {{ frame = next }}
    }}
    try await ackAll()
    if let next = try await driver.send(.library) {{
      frame = next
      try await ackAll()
    }}
    // Drive real WKApplicationDelegate lifecycle transitions including duplicate FOREGROUND
    // (willEnterForeground + didBecomeActive) followed by Background (B.8).
    Task {{
      try? await Task.sleep(nanoseconds: 150_000_000)
      probeDel.host?.deliverLifeEvent(2, taskId: 0)
      try? await Task.sleep(nanoseconds: 50_000_000)
      probeDel.host?.deliverLifeEvent(1, taskId: 0)
      try? await Task.sleep(nanoseconds: 30_000_000)
      probeDel.host?.deliverLifeEvent(1, taskId: 0)
      try? await Task.sleep(nanoseconds: 50_000_000)
      probeDel.host?.deliverLifeEvent(2, taskId: 0)
    }}
    var iter = stream.makeAsyncIterator()
    for _ in 0..<80 {{
      let texts = frame.items.map(\.title)
      let hasT = texts.contains {{ $0.hasPrefix("TIMERS:true:true:true:true") }}
      let hasL = texts.contains {{ $0 == "LIFE:fg:true:Some(Background):Some(Foreground):Some(Background)" }}
      let hasS = texts.contains {{ $0 == "SECRETS:big=73728:gone=true:denied=true:pub=65:sig=true:ecdh=true:kgone=true" }}
      let hasF = texts.contains {{ $0 == "FILES:asset=watch-asset-ok:rd=watch-files:list=hello.txt:watch=true:pick_unsup=true" }}
      let hasB = texts.contains {{ $0 == "BG:system-relaunch" }}
      if hasT && hasL && hasS && hasF && hasB {{
        print("WATCH_RS_OK:" + texts.joined(separator: "|"))
        // Now verify headless background wake (WKApplicationRefreshBackgroundTask path).
        let cancel = ExactBgCancel()
        let ok = exactWatchRunBackground(source: "bgTick", cancel: cancel)
        guard ok else {{
          fputs("WATCH_BG_WAKE_FAIL\n", stderr)
          exit(2)
        }}
        print("WATCH_RS_BG_WAKE_OK")
        // Direct-vs-Exact measurements on Watch Simulator (real live WatchDriver + LibraryServicesHost).
        let dTimer = directTimerMedianUs()
        let dSec = directKeychainMedianUs()
        let dFile = directFileMedianUs()
        let dLife = directLifeMedianUs()
        let dBg = directBgMedianUs()
        guard let benchTarget = frame.items.first(where: {{ $0.title == "Bench" }})?.target else {{
          fputs("WATCH_BENCH_BTN_MISSING\n", stderr)
          exit(3)
        }}
        if let next = try await driver.send(.press(benchTarget)) {{
          frame = next
          try await ackAll()
        }}
        var benchLine = ""
        for _ in 0..<80 {{
          if let found = frame.items.map(\.title).first(where: {{ $0.hasPrefix("BENCH:") }}) {{
            benchLine = String(found.dropFirst("BENCH:".count))
            break
          }}
          guard await iter.next() != nil else {{ break }}
          if let next = try await driver.send(.library) {{
            frame = next
            try await ackAll()
          }}
        }}
        guard !benchLine.isEmpty else {{
          fputs("WATCH_BENCH_TIMEOUT\n", stderr)
          exit(4)
        }}
        print("WATCH_BENCH direct_timer_us=\(dTimer) direct_secret_us=\(dSec) direct_file_us=\(dFile) direct_life_us=\(dLife) direct_bg_us=\(dBg) \(benchLine)")
        return
      }}
      guard await iter.next() != nil else {{ break }}
      if let next = try await driver.send(.library) {{
        frame = next
        try await ackAll()
      }}
    }}
    fputs("WATCH_RS_TIMEOUT:\(frame.items.map(\.title))\n", stderr)
    exit(1)
  }}
}}
"#,
            rs_bundle.join("watch.plan").display().to_string()
        ),
    )
    .unwrap();

    // Put the probe executable inside a tiny .app bundle with `assets/` and simulator Keychain entitlements!
    let rs_probe_bundle = rs_work.join("WatchSvcProbe.app");
    fs::create_dir_all(rs_probe_bundle.join("assets")).unwrap();
    fs::write(
        rs_probe_bundle.join("assets/watch-probe.txt"),
        "watch-asset-ok",
    )
    .unwrap();
    fs::copy(
        rs_bundle.join("watch.plan"),
        rs_probe_bundle.join("watch.plan"),
    )
    .unwrap();
    fs::copy(
        rs_bundle.join("Info.plist"),
        rs_probe_bundle.join("Info.plist"),
    )
    .unwrap();
    let _ = run(
        "/usr/bin/plutil",
        &strings(&[
            "-replace",
            "CFBundleExecutable",
            "-string",
            "WatchSvcProbe",
            rs_probe_bundle.join("Info.plist").to_str().unwrap(),
        ]),
    );
    let rs_probe = rs_probe_bundle.join("WatchSvcProbe");
    let watch_archive = session(&plat, &rs_prod).unwrap();
    let mut probe_args = strings(&["--sdk", plat.sdk]);
    probe_args.extend(swift_link::optimized_module(
        "WatchSvcProbe",
        "5",
        &sdk,
        &triple,
    ));
    probe_args.extend(strings(&[
        "-D",
        "WATCH_APP_CODE",
        "-D",
        "WATCH_APP_SERVICES",
        "-D",
        "WATCH_APP_BACKGROUND",
        "-I",
        rs_work.to_str().unwrap(),
        "-import-objc-header",
        rs_work.join("Watch.h").to_str().unwrap(),
        rs_work.join("Scene.swift").to_str().unwrap(),
        root()
            .join("apple/watch/WatchDriver.swift")
            .to_str()
            .unwrap(),
        root()
            .join("apple/native-views/LibraryServices.swift")
            .to_str()
            .unwrap(),
        rs_probe_src.to_str().unwrap(),
        watch_archive.to_str().unwrap(),
        rs_work.join("app-code/entry.o").to_str().unwrap(),
        rs_work.join("app-code/AppCode.o").to_str().unwrap(),
        "-Xlinker",
        "-dead_strip",
        "-o",
        rs_probe.to_str().unwrap(),
    ]));
    let empty_manifest = contract::Manifest::default();
    let mut ent = exact_apple_stamp::plist::Entitlements::new(
        &empty_manifest,
        "org.example.watchsvcrs",
        exact_apple_stamp::SdkTarget::Simulator,
        false,
        false,
        false,
    )
    .watch_app(&empty_manifest);
    let own = ent.application_identifier.clone();
    ent.keychain_access_groups.push(own);
    let sections =
        swift_link::entitle_simulator(&mut probe_args, &rs_probe_bundle, true, &ent).unwrap();
    run_swift(&probe_args, &rs_out).unwrap();
    sections.remove().unwrap();
    publication::sign_simulator(&rs_probe_bundle).unwrap();

    let rs_probe_out = run(
        "xcrun",
        &strings(&["simctl", "spawn", &udid, rs_probe.to_str().unwrap()]),
    )
    .unwrap();
    println!("{rs_probe_out}");
    assert!(rs_probe_out.contains("WATCH_RS_OK:"), "{rs_probe_out}");
    assert!(
        rs_probe_out.contains("WATCH_RS_BG_WAKE_OK"),
        "{rs_probe_out}"
    );
    assert!(rs_probe_out.contains("WATCH_BENCH "), "{rs_probe_out}");

    // 3. C Watch app (`app.c`) exercising all 5 services on the same Watch Simulator.
    let c_dir = tempfile::tempdir().unwrap();
    let c_app = c_dir.path();
    fs::create_dir_all(c_app.join("assets")).unwrap();
    fs::write(c_app.join("assets/watch-probe.txt"), "watch-asset-ok").unwrap();
    fs::write(
        c_app.join("app.json"),
        json!({
            "app": {"id": "org.example.watchsvcc", "name": "WatchSvcC"},
            "grants": [
                "secret.keep token",
                "secret.keep hw_key",
                "secret.keep hw_peer",
                "background.sync"
            ],
            "background_tasks": [
                { "id": "sync", "kind": "refresh", "handler": "bgTick" }
            ],
            "watch": {"component": "WatchSvc", "source": "watch.contract"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(c_app.join("watch.contract"), WATCH_SERVICES_C_CONTRACT).unwrap();
    fs::write(c_app.join("app.contract"), WATCH_SERVICES_C_CONTRACT).unwrap();
    fs::write(c_app.join("app.c"), WATCH_SERVICES_C).unwrap();

    let c_out = c_app.join("out");
    let (c_bundle, c_prod, _) =
        build_watch_bundle_mode(c_app, "org.example.watchsvcc", "WatchSvcC", false, &c_out);
    assert!(
        c_prod.services.timers
            && c_prod.services.life
            && c_prod.services.secrets
            && c_prod.services.files
            && c_prod.services.background
    );
    let c_work = c_out.join("work");
    let c_probe_src = c_work.join("WatchCSvcProbe.swift");
    fs::write(
        &c_probe_src,
        format!(
            r#"import Foundation
@main struct WatchCSvcProbe {{
  @MainActor static func main() async throws {{
    let driver = WatchDriver(
      plan: URL(fileURLWithPath: {:?}), measure: measureText,
      size: WatchSize(width: 198, height: 242, font: 17))
    var frame = driver.initial!
    let stream = AsyncStream<Void> {{ cont in
      driver.onWake {{ cont.yield(()) }}
      Task.detached {{
        for _ in 0..<100 {{
          try? await Task.sleep(nanoseconds: 150_000_000)
          cont.yield(())
        }}
        cont.finish()
      }}
    }}
    func ackAll() async throws {{
      while let next = try await driver.send(.shown(frame.ack)) {{ frame = next }}
    }}
    try await ackAll()
    if let next = try await driver.send(.library) {{
      frame = next
      try await ackAll()
    }}
    var iter = stream.makeAsyncIterator()
    for _ in 0..<80 {{
      let texts = frame.items.map(\.title)
      if texts.contains("C_TIMERS_OK")
        && texts.contains("C_LIFE_OK")
        && texts.contains("C_SECRETS_OK")
        && texts.contains("C_FILES_OK")
        && texts.contains("C_BG:system-relaunch")
      {{
        let cancel = ExactBgCancel()
        let ok = exactWatchRunBackground(source: "bgTick", cancel: cancel)
        guard ok else {{
          fputs("WATCH_C_BG_FAIL\n", stderr)
          exit(2)
        }}
        print("WATCH_C_OK:" + texts.joined(separator: "|"))
        return
      }}
      guard await iter.next() != nil else {{ break }}
      if let next = try await driver.send(.library) {{
        frame = next
        try await ackAll()
      }}
    }}
    fputs("WATCH_C_TIMEOUT:\(frame.items.map(\.title))\n", stderr)
    exit(1)
  }}
}}
"#,
            c_bundle.join("watch.plan").display().to_string()
        ),
    )
    .unwrap();
    let c_probe_bundle = c_work.join("WatchCSvcProbe.app");
    fs::create_dir_all(c_probe_bundle.join("assets")).unwrap();
    fs::write(
        c_probe_bundle.join("assets/watch-probe.txt"),
        "watch-asset-ok",
    )
    .unwrap();
    fs::copy(
        c_bundle.join("watch.plan"),
        c_probe_bundle.join("watch.plan"),
    )
    .unwrap();
    fs::copy(
        c_bundle.join("Info.plist"),
        c_probe_bundle.join("Info.plist"),
    )
    .unwrap();
    let _ = run(
        "/usr/bin/plutil",
        &strings(&[
            "-replace",
            "CFBundleExecutable",
            "-string",
            "WatchCSvcProbe",
            c_probe_bundle.join("Info.plist").to_str().unwrap(),
        ]),
    );
    let c_probe = c_probe_bundle.join("WatchCSvcProbe");
    let c_archive = session(&plat, &c_prod).unwrap();
    let mut c_args = strings(&["--sdk", plat.sdk]);
    c_args.extend(swift_link::optimized_module(
        "WatchCSvcProbe",
        "5",
        &sdk,
        &triple,
    ));
    c_args.extend(strings(&[
        "-D",
        "WATCH_APP_CODE",
        "-D",
        "WATCH_APP_SERVICES",
        "-D",
        "WATCH_APP_BACKGROUND",
        "-I",
        c_work.to_str().unwrap(),
        "-import-objc-header",
        c_work.join("Watch.h").to_str().unwrap(),
        c_work.join("Scene.swift").to_str().unwrap(),
        root()
            .join("apple/watch/WatchDriver.swift")
            .to_str()
            .unwrap(),
        root()
            .join("apple/native-views/LibraryServices.swift")
            .to_str()
            .unwrap(),
        c_probe_src.to_str().unwrap(),
        c_archive.to_str().unwrap(),
        c_work.join("app-code/entry.o").to_str().unwrap(),
        c_work.join("app-code/AppCode.o").to_str().unwrap(),
        "-Xlinker",
        "-dead_strip",
        "-o",
        c_probe.to_str().unwrap(),
    ]));
    let mut c_ent = exact_apple_stamp::plist::Entitlements::new(
        &empty_manifest,
        "org.example.watchsvcc",
        exact_apple_stamp::SdkTarget::Simulator,
        false,
        false,
        false,
    )
    .watch_app(&empty_manifest);
    let c_own = c_ent.application_identifier.clone();
    c_ent.keychain_access_groups.push(c_own);
    let c_sections =
        swift_link::entitle_simulator(&mut c_args, &c_probe_bundle, true, &c_ent).unwrap();
    run_swift(&c_args, &c_out).unwrap();
    c_sections.remove().unwrap();
    publication::sign_simulator(&c_probe_bundle).unwrap();

    let c_probe_out = run(
        "xcrun",
        &strings(&["simctl", "spawn", &udid, c_probe.to_str().unwrap()]),
    )
    .unwrap();
    println!("{c_probe_out}");
    assert!(c_probe_out.contains("WATCH_C_OK:"), "{c_probe_out}");
}
