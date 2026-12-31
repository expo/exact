//! Shared desktop session test suite for compiled app code (`app.rs` and `app.c`, LLP 1279).
//! Included by both `host/linux/tests/app_code.rs` and `host/windows/tests/app_code.rs` so both
//! hosts test the exact same `fixture.rs` and `fixture.c` end to end.
use crate::exact_linux::{
    app_code::{AppCode, ScriptWithAppCode},
    Calls, Host, Http,
};
use exact_js_ts_build::{calls, direct::DirectSurface, PublicEnv};
use exact_library_build::{build_shared, direct, Host as BuildHost};
use exact_plan::Plan;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const FIXTURE_RS: &str = include_str!("fixture.rs");
const FIXTURE_C: &str = include_str!("fixture.c");

const APP_TS: &str = r#"import { best } from "exact:app";
import { table } from "exact:table";

export function orders(): { price: number; qty: number; active: boolean }[] {
    return [
        { price: 10, qty: 3, active: true },
        { price: 7, qty: 2, active: false },
        { price: 5, qty: 4, active: true },
    ];
}

export function directTotal(): number {
    return best(
        table.Order([
            { price: 10, qty: 2, active: true },
            { price: 4, qty: 5, active: true },
            { price: 50, qty: 1, active: false },
        ]),
        5,
    );
}
"#;

const CONTRACT_TEMPLATE: &str = r#"type Order = { price: number, qty: number, active: bool }

routes nav:
  home "/"
  detail "/detail"

component App:
  state runSlow = false
  state runSecond = false
  state runDrop = false
  state runBurst = false
  state runSpawn = false
  resource greet = greeting() as shape string else empty()
  resource second = fast() when runSecond as shape string else empty()
  resource held = slow("{HOLD_URL}") when runSlow as shape string else empty()
  resource dropped = slow("{DROP_URL}") when runDrop as shape string else empty()
  resource bursted = burst("{BASE_URL}", 200) when runBurst as shape number else empty()
  resource spawned = spawnBg("{SPAWN_URL}") when runSpawn as shape string else empty()
  resource rows = orders() as shape Order[] else empty()
  resource tableSum = sumOrders(rows) when rows.length > 0 as shape number else empty()
  resource directSum = directTotal() as shape number else empty()
  mutation writeCall as shape string
  mutation denyCall as shape number
  derive writeErr = match failure(writeCall) { case some(f) => f.code, case none => "none" }
  derive denyErr = match failure(denyCall) { case some(f) => f.code, case none => "none" }
  action startSlow:
    runSlow = true
  action startSecond:
    runSecond = true
  action startDrop:
    runDrop = true
  action stopDrop:
    runDrop = false
  action startBurst:
    runBurst = true
  action startSpawn:
    runSpawn = true
  action triggerWritePanic:
    send writeCall = writeThenPanic("{WRITE_URL}", "once-only")
  action triggerDenied:
    send denyCall = denied("{DENIED_URL}")
  action goDetail:
    nav = open(nav, path("detail"))
  view:
    column:
      if top(nav).name == "home":
        column:
          text `greet:${greet}` testId="greet"
          text `second:${second}` testId="second"
          text `held:${pending(held) ? "pending" : held}` testId="held"
          text `dropped:${pending(dropped) ? "pending" : dropped}` testId="dropped"
          text `burst:${bursted}` testId="burst"
          text `spawn:${spawned}` testId="spawn"
          text `table:${tableSum}` testId="table"
          text `direct:${directSum}` testId="direct"
          text `writeErr:${writeErr}` testId="writeErr"
          text `denyErr:${denyErr}` testId="denyErr"
          button press=startSlow testId="start-slow":
            text "StartSlow"
          button press=startSecond testId="start-second":
            text "StartSecond"
          button press=startDrop testId="start-drop":
            text "StartDrop"
          button press=stopDrop testId="stop-drop":
            text "StopDrop"
          button press=startBurst testId="start-burst":
            text "StartBurst"
          button press=startSpawn testId="start-spawn":
            text "StartSpawn"
          button press=triggerWritePanic testId="write-panic":
            text "WritePanic"
          button press=triggerDenied testId="denied":
            text "Denied"
          button press=goDetail testId="go-detail":
            text "GoDetail"
      if top(nav).name == "detail":
        text "on-detail" testId="detail"
"#;

const C_CONTRACT: &str = r#"component App:
  resource msg = hello() as shape string else empty()
  view:
    text msg testId="c-msg"
"#;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap()
}

fn text_of<C: Calls, H: Http>(host: &Host<C, H>, test_id: &str) -> Option<String> {
    host.text(test_id)
}

fn wait_until<C: Calls, H: Http>(
    host: &mut Host<C, H>,
    wakes: &mpsc::Receiver<()>,
    what: &str,
    mut done: impl FnMut(&Host<C, H>) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        host.settle().unwrap();
        host.frame().unwrap();
        if done(host) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: greet={:?} second={:?} held={:?} dropped={:?} table={:?} direct={:?} writeErr={:?} denyErr={:?} detail={:?} c-msg={:?}",
            text_of(host, "greet"),
            text_of(host, "second"),
            text_of(host, "held"),
            text_of(host, "dropped"),
            text_of(host, "table"),
            text_of(host, "direct"),
            text_of(host, "writeErr"),
            text_of(host, "denyErr"),
            text_of(host, "detail"),
            text_of(host, "c-msg"),
        );
        let _ = wakes.recv_timeout(Duration::from_millis(50));
    }
}

fn press_test_id<C: Calls, H: Http>(host: &mut Host<C, H>, test_id: &str) {
    let id = host
        .find(test_id)
        .unwrap_or_else(|| panic!("missing testId {test_id}"));
    host.press(id).unwrap();
    host.settle().unwrap();
    host.frame().unwrap();
}

struct TestServer {
    addr: SocketAddr,
    writes: Arc<AtomicUsize>,
    burst_conns: Arc<AtomicUsize>,
    spawn_seen: Arc<AtomicBool>,
    hold_release: Arc<Mutex<Option<mpsc::Sender<()>>>>,
    hold_seen: Arc<AtomicBool>,
    drop_seen: Arc<AtomicBool>,
    drop_closed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl TestServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let writes = Arc::new(AtomicUsize::new(0));
        let burst_conns = Arc::new(AtomicUsize::new(0));
        let spawn_seen = Arc::new(AtomicBool::new(false));
        let hold_seen = Arc::new(AtomicBool::new(false));
        let drop_seen = Arc::new(AtomicBool::new(false));
        let drop_closed = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<()>();
        let hold_rx = Arc::new(Mutex::new(Some(rx)));
        let hold_release = Arc::new(Mutex::new(Some(tx)));

        let s_writes = writes.clone();
        let s_burst_conns = burst_conns.clone();
        let s_spawn_seen = spawn_seen.clone();
        let s_hold_seen = hold_seen.clone();
        let s_drop_seen = drop_seen.clone();
        let s_drop_closed = drop_closed.clone();
        let s_stop = stop.clone();

        thread::spawn(move || {
            while !s_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let writes = s_writes.clone();
                        let burst_conns = s_burst_conns.clone();
                        let spawn_seen = s_spawn_seen.clone();
                        let hold_seen = s_hold_seen.clone();
                        let drop_seen = s_drop_seen.clone();
                        let drop_closed = s_drop_closed.clone();
                        let hold_rx = hold_rx.clone();
                        let stop = s_stop.clone();
                        thread::spawn(move || {
                            handle_conn(
                                &mut stream,
                                writes,
                                burst_conns,
                                spawn_seen,
                                hold_seen,
                                drop_seen,
                                drop_closed,
                                hold_rx,
                                stop,
                            );
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            addr,
            writes,
            burst_conns,
            spawn_seen,
            hold_release,
            hold_seen,
            drop_seen,
            drop_closed,
            stop,
        }
    }

    fn release_hold(&self) {
        if let Some(tx) = self.hold_release.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.release_hold();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_conn(
    stream: &mut TcpStream,
    writes: Arc<AtomicUsize>,
    burst_conns: Arc<AtomicUsize>,
    spawn_seen: Arc<AtomicBool>,
    hold_seen: Arc<AtomicBool>,
    drop_seen: Arc<AtomicBool>,
    drop_closed: Arc<AtomicBool>,
    hold_rx: Arc<Mutex<Option<mpsc::Receiver<()>>>>,
    stop: Arc<AtomicBool>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut counted_burst = false;
    let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
    loop {
        let mut first = String::new();
        match std::io::BufRead::read_line(&mut reader, &mut first) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let mut content_len = 0usize;
        loop {
            let mut line = String::new();
            match std::io::BufRead::read_line(&mut reader, &mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
        }
        if content_len > 0 {
            let mut body = vec![0u8; content_len];
            if reader.read_exact(&mut body).is_err() {
                return;
            }
        }
        let path = first.split_whitespace().nth(1).unwrap_or("/");
        match path {
            "/hold" => {
                hold_seen.store(true, Ordering::SeqCst);
                if let Some(rx) = hold_rx.lock().unwrap().take() {
                    let _ = rx.recv_timeout(Duration::from_secs(10));
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nreleased",
                );
                return;
            }
            "/drop" => {
                drop_seen.store(true, Ordering::SeqCst);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                let deadline = Instant::now() + Duration::from_secs(10);
                let mut probe = [0u8; 16];
                while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                    match stream.read(&mut probe) {
                        Ok(0) => {
                            drop_closed.store(true, Ordering::SeqCst);
                            return;
                        }
                        Err(e)
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) => {}
                        Err(_) => {
                            drop_closed.store(true, Ordering::SeqCst);
                            return;
                        }
                        Ok(_) => {}
                    }
                }
                return;
            }
            "/write" => {
                writes.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nwritten",
                );
                return;
            }
            "/spawn" => {
                spawn_seen.store(true, Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
                return;
            }
            p if p.starts_with("/burst/") => {
                if !counted_burst {
                    counted_burst = true;
                    burst_conns.fetch_add(1, Ordering::SeqCst);
                }
                if stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .is_err()
                {
                    return;
                }
            }
            _ => {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                return;
            }
        }
    }
}

pub fn run_desktop_session(
    build_host: BuildHost,
    contract_target: &str,
    admit_hook: impl Fn(&Plan, &ScriptWithAppCode<()>),
) {
    let server = TestServer::start();
    let denied_server = TcpListener::bind("127.0.0.1:0").unwrap();
    let denied_addr = denied_server.local_addr().unwrap();

    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let manifest_json = serde_json::json!({
        "app": { "id": "dev.exact.desktoptest", "name": "DesktopTest" },
        "grants": [format!("net.fetch http://{}", server.addr)]
    });
    std::fs::write(
        app.join("app.json"),
        serde_json::to_string_pretty(&manifest_json).unwrap(),
    )
    .unwrap();
    let contract_src = CONTRACT_TEMPLATE
        .replace("{BASE_URL}", &format!("http://{}", server.addr))
        .replace("{HOLD_URL}", &format!("http://{}/hold", server.addr))
        .replace("{DROP_URL}", &format!("http://{}/drop", server.addr))
        .replace("{SPAWN_URL}", &format!("http://{}/spawn", server.addr))
        .replace("{WRITE_URL}", &format!("http://{}/write", server.addr))
        .replace("{DENIED_URL}", &format!("http://{denied_addr}/secret"));
    std::fs::write(app.join("app.contract"), &contract_src).unwrap();
    std::fs::write(app.join("app.rs"), FIXTURE_RS).unwrap();
    std::fs::write(app.join("app.ts"), APP_TS).unwrap();

    let compiled = contract::CompileSession::new()
        .compile_path_ported_for_target(&app.join("app.contract"), contract_target)
        .unwrap();
    let contract::PortCompiled::Ordinary(plan, map) = compiled else {
        panic!("expected ordinary plan");
    };

    let plans = contract::app_code_plans(app, Some(&plan), Some(contract_target)).unwrap();
    let work = tempfile::tempdir().unwrap();
    let lib_name = exact_library_build::library_file(build_host);
    let lib_path = work.path().join(lib_name);
    build_shared(
        app,
        &workspace_root(),
        &work.path().join("build"),
        build_host,
        exact_toolchain_api::TARGET,
        &manifest_json,
        Some(&plans),
        false,
        &lib_path,
    )
    .unwrap();

    let owned = vec![
        "greeting".to_owned(),
        "slow".to_owned(),
        "fast".to_owned(),
        "burst".to_owned(),
        "spawnBg".to_owned(),
        "writeThenPanic".to_owned(),
        "sumOrders".to_owned(),
        "denied".to_owned(),
    ];
    let inspected = direct::inspect(app).unwrap();
    let surface = DirectSurface {
        tables: inspected.tables,
        functions: inspected.functions,
    };
    let decls = contract::typescript_exporting(&plan, None, &owned).unwrap();
    let env = PublicEnv::for_app(map.app_settings().unwrap(), map.api_bases().keys().cloned());
    let ibc = calls::compile_with_direct(
        app,
        &decls,
        &["orders".to_owned(), "directTotal".to_owned()],
        false,
        &env,
        Some(&surface),
    )
    .unwrap();

    let dev_nav = tempfile::tempdir().unwrap();
    let app_code = AppCode::open_file(&lib_path, None, &plan, true)
        .unwrap()
        .with_dev_nav(Some(dev_nav.path().to_path_buf()));
    let calls_carrier = ScriptWithAppCode::open(app_code, plan.clone(), ibc.clone(), ()).unwrap();
    admit_hook(&plan, &calls_carrier);

    let (wake_tx, wake_rx) = mpsc::channel();
    let mut host = Host::boot(plan.clone(), "/", calls_carrier, (), (800, 600)).unwrap();
    host.wake_with(Box::new(move || {
        let _ = wake_tx.send(());
    }));

    // 1. Resource answer, IBSL table view (`sumOrders`), and direct function (`exact:app` + `exact:table`).
    wait_until(&mut host, &wake_rx, "initial resources", |h| {
        text_of(h, "greet").as_deref() == Some("greet:hello from app.rs")
            && text_of(h, "table").as_deref() == Some("table:50")
            && text_of(h, "direct").as_deref() == Some("direct:20")
    });

    // 2. Hold one HTTP call while another call (`fast`) answers and an ungranted HTTP call fails,
    //    then release the held call.
    press_test_id(&mut host, "start-slow");
    let hold_deadline = Instant::now() + Duration::from_secs(10);
    while !server.hold_seen.load(Ordering::SeqCst) {
        assert!(
            Instant::now() < hold_deadline,
            "held request never reached server"
        );
        host.settle().unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(text_of(&host, "held").as_deref(), Some("held:pending"));
    press_test_id(&mut host, "start-second");
    press_test_id(&mut host, "denied");
    wait_until(
        &mut host,
        &wake_rx,
        "second call + denied error while held",
        |h| {
            text_of(h, "second").as_deref() == Some("second:fast-ok")
                && text_of(h, "denyErr").is_some_and(|t| t != "denyErr:none")
        },
    );
    assert_eq!(text_of(&host, "held").as_deref(), Some("held:pending"));
    server.release_hold();
    wait_until(&mut host, &wake_rx, "held call released", |h| {
        text_of(h, "held").as_deref() == Some("held:200:released")
    });

    // 2b. 200 concurrent requests via `join_all` reuse pooled connections, and `spawn` runs
    //     session-owned work after its caller returns.
    press_test_id(&mut host, "start-burst");
    wait_until(&mut host, &wake_rx, "200 concurrent burst", |h| {
        text_of(h, "burst").as_deref() == Some("burst:200")
    });
    assert!(
        server.burst_conns.load(Ordering::SeqCst) <= 100,
        "200 concurrent burst opened {} sockets instead of reusing pooled connections",
        server.burst_conns.load(Ordering::SeqCst)
    );
    press_test_id(&mut host, "start-spawn");
    wait_until(&mut host, &wake_rx, "spawned source", |h| {
        text_of(h, "spawn").as_deref() == Some("spawn:spawned")
    });
    let spawn_deadline = Instant::now() + Duration::from_secs(5);
    while !server.spawn_seen.load(Ordering::SeqCst) {
        assert!(
            Instant::now() < spawn_deadline,
            "spawned background HTTP request never reached server"
        );
        thread::sleep(Duration::from_millis(5));
    }

    // 3. Panic after write delivers E_UNKNOWN and executes the write exactly once.
    press_test_id(&mut host, "write-panic");
    wait_until(&mut host, &wake_rx, "write panic E_UNKNOWN", |h| {
        text_of(h, "writeErr").as_deref() == Some("writeErr:E_UNKNOWN")
    });
    assert_eq!(server.writes.load(Ordering::SeqCst), 1);

    // 4. Dropped call stops its HTTP request and delivers no answer.
    press_test_id(&mut host, "start-drop");
    let drop_deadline = Instant::now() + Duration::from_secs(10);
    while !server.drop_seen.load(Ordering::SeqCst) {
        assert!(
            Instant::now() < drop_deadline,
            "drop request never reached server"
        );
        host.settle().unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    press_test_id(&mut host, "stop-drop");
    let close_deadline = Instant::now() + Duration::from_secs(10);
    while !server.drop_closed.load(Ordering::SeqCst) {
        assert!(
            Instant::now() < close_deadline,
            "dropped request was not stopped"
        );
        host.settle().unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    host.settle().unwrap();
    host.frame().unwrap();
    assert_eq!(text_of(&host, "dropped").as_deref(), Some("dropped:"));

    // 5. Dev navigation snapshot persists across session restart.
    press_test_id(&mut host, "go-detail");
    wait_until(&mut host, &wake_rx, "detail route", |h| {
        text_of(h, "detail").as_deref() == Some("on-detail")
    });
    drop(host);

    let app_code2 = AppCode::open_file(&lib_path, None, &plan, true)
        .unwrap()
        .with_dev_nav(Some(dev_nav.path().to_path_buf()));
    let calls2 = ScriptWithAppCode::open(app_code2, plan.clone(), ibc, ()).unwrap();
    let mut restored = Host::boot(plan, "/", calls2, (), (800, 600)).unwrap();
    restored.frame().unwrap();
    assert_eq!(text_of(&restored, "detail").as_deref(), Some("on-detail"));

    // 6. Real `app.c` compiled, loaded, and answering a resource.
    let c_dir = tempfile::tempdir().unwrap();
    let c_manifest = serde_json::json!({ "app": { "id": "dev.exact.ctest", "name": "CTest" } });
    std::fs::write(c_dir.path().join("app.json"), c_manifest.to_string()).unwrap();
    std::fs::write(c_dir.path().join("app.contract"), C_CONTRACT).unwrap();
    std::fs::write(c_dir.path().join("app.c"), FIXTURE_C).unwrap();
    let c_plan = contract::compile(C_CONTRACT).unwrap();
    let c_lib = work.path().join(format!("c_{lib_name}"));
    build_shared(
        c_dir.path(),
        &workspace_root(),
        &work.path().join("build-c"),
        build_host,
        exact_toolchain_api::TARGET,
        &c_manifest,
        None,
        false,
        &c_lib,
    )
    .unwrap();
    let c_code = AppCode::open_file(&c_lib, None, &c_plan, false).unwrap();
    let (c_tx, c_rx) = mpsc::channel();
    let mut c_host = Host::boot(c_plan, "/", c_code, (), (800, 600)).unwrap();
    c_host.wake_with(Box::new(move || {
        let _ = c_tx.send(());
    }));
    wait_until(&mut c_host, &c_rx, "app.c greeting", |h| {
        text_of(h, "c-msg").as_deref() == Some("hello from app.c")
    });
}

/// Runs `app.rs` beside a second Rust `Calls` provider (representing `rust.module.package`
/// queries) in one headless desktop session on both Linux and Windows (LLP 1279).
pub(crate) fn run_queries_combine(build_host: BuildHost, label: &str) {
    struct CombinedCalls {
        app_code: AppCode,
    }

    impl std::panic::UnwindSafe for CombinedCalls {}

    impl Calls for CombinedCalls {
        fn cancellable() -> bool {
            true
        }

        fn cancel(&mut self, key: u64) {
            self.app_code.cancel(key);
        }

        fn call_bytes(
            &mut self,
            source: &str,
            args: &[u8],
            answer: crate::exact_linux::Answer,
        ) -> Option<crate::exact_linux::Answer> {
            self.app_code.call_bytes(source, args, answer)
        }

        fn poll(&mut self) {
            self.app_code.poll();
        }

        fn call(
            &mut self,
            source: &str,
            _args: &[exact_plan::Value],
            answer: crate::exact_linux::Answer,
        ) {
            if source == "fromQuery" {
                answer.give(Ok(exact_plan::Value::from("query:ok")));
            } else {
                answer.give(Err(format!("unexpected source {source}")));
            }
        }
    }

    let work = tempfile::tempdir().unwrap();
    let app_dir = work.path().join("app");
    std::fs::create_dir_all(&app_dir).unwrap();
    let manifest =
        serde_json::json!({ "app": { "id": format!("dev.exact.{label}.combo"), "name": "Combo" } });
    let contract_src = r#"component App:
  resource a = fromRs() as shape string else empty()
  resource b = fromQuery() as shape string else empty()
  view:
    column:
      text `${a}|${b}` testId="combo"
"#;
    std::fs::write(app_dir.join("app.json"), manifest.to_string()).unwrap();
    std::fs::write(app_dir.join("app.contract"), contract_src).unwrap();
    std::fs::write(
        app_dir.join("app.rs"),
        r#"use exact_app::Error;
#[derive(Default)]
struct ComboApp;
exact_app::export!(ComboApp: fromRs);
impl ComboApp {
    async fn from_rs(&self) -> Result<String, Error> { Ok("rs:ok".into()) }
}
"#,
    )
    .unwrap();
    let plan = contract::compile(contract_src).unwrap();
    let plans = contract::app_code_plans(&app_dir, None, Some(label)).unwrap();
    let lib_name = if cfg!(windows) {
        "exact_app_code.dll"
    } else {
        "libexact_app_code.so"
    };
    let lib_path = work.path().join(lib_name);
    build_shared(
        &app_dir,
        &workspace_root(),
        &work.path().join("build-rs"),
        build_host,
        exact_toolchain_api::TARGET,
        &manifest,
        Some(&plans),
        false,
        &lib_path,
    )
    .unwrap();
    let app_code = AppCode::open_file(&lib_path, None, &plan, false).unwrap();
    let (tx, rx) = mpsc::channel();
    let mut host = Host::boot(plan, "/", CombinedCalls { app_code }, (), (800, 600)).unwrap();
    host.wake_with(Box::new(move || {
        let _ = tx.send(());
    }));
    wait_until(&mut host, &rx, "app.rs + Rust query", |h| {
        text_of(h, "combo").as_deref() == Some("rs:ok|query:ok")
    });
}
