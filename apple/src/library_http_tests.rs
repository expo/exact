//! Live `URLSession` verification of `apple/native-views/LibraryHttp.swift` on macOS.
use super::*;
use exact_grants::{policy::AppGrantPolicy, GrantSet, HttpMethod, Origin};
use exact_service_authority::CapSecSession;
use exact_service_http::{HopOutcome, HttpExchange};
use std::{
    ffi::CString,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

struct SwiftHooks {
    default: Hooks,
    short_idle: Hooks,
}

fn load_swift_hooks() -> SwiftHooks {
    let dir = std::env::temp_dir().join(format!(
        "exact-library-http-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let header = dir.join("Bridge.h");
    std::fs::write(
        &header,
        "#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n\
bool exact_library_http_install(void *, void *(*)(void *, void (*)(void *, uint64_t, bool, uint16_t, const uint8_t *, size_t, const uint8_t *, size_t), void (*)(void *)), void (*)(void *, uint64_t, const uint8_t *, size_t, const uint8_t *, size_t, uint8_t, uint64_t), void (*)(void *, uint64_t), void (*)(void *));\n",
    )
    .unwrap();
    let bridge = dir.join("Bridge.swift");
    std::fs::write(
        &bridge,
        r#"import Foundation

public typealias TestComplete = @convention(c) (
  UnsafeMutableRawPointer?, UInt64, Bool, UInt16,
  UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int
) -> Void
public typealias TestRelease = @convention(c) (UnsafeMutableRawPointer?) -> Void
public typealias TestOpen = @convention(c) (UnsafeMutableRawPointer?, TestComplete?, TestRelease?) -> UnsafeMutableRawPointer?
public typealias TestStart = @convention(c) (UnsafeMutableRawPointer?, UInt64, UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int, UInt8, UInt64) -> Void
public typealias TestCancel = @convention(c) (UnsafeMutableRawPointer?, UInt64) -> Void
public typealias TestClose = @convention(c) (UnsafeMutableRawPointer?) -> Void

@_cdecl("exact_library_http_install")
public func exactLibraryHttpInstallStub(
  _ worker: UnsafeMutableRawPointer?,
  _ open: TestOpen?,
  _ start: TestStart?,
  _ cancel: TestCancel?,
  _ close: TestClose?
) -> Bool { true }

@_cdecl("test_library_http_open")
public func testLibraryHttpOpen(
  _ ctx: UnsafeMutableRawPointer?,
  _ complete: TestComplete?,
  _ release: TestRelease?
) -> UnsafeMutableRawPointer? {
  openLibraryHTTP(ctx, complete, release)
}

@_cdecl("test_library_http_open_short_idle")
public func testLibraryHttpOpenShortIdle(
  _ ctx: UnsafeMutableRawPointer?,
  _ complete: TestComplete?,
  _ release: TestRelease?
) -> UnsafeMutableRawPointer? {
  guard let complete, let release else { return nil }
  let pool = LibraryHttpPool(context: ctx, complete: complete, release: release, idleTimeout: 0.4)
  return Unmanaged.passRetained(pool).toOpaque()
}

@_cdecl("test_library_http_start")
public func testLibraryHttpStart(
  _ pool: UnsafeMutableRawPointer?, _ id: UInt64,
  _ head: UnsafePointer<UInt8>?, _ headLen: Int,
  _ body: UnsafePointer<UInt8>?, _ bodyLen: Int,
  _ timeoutKind: UInt8, _ timeoutMs: UInt64
) {
  startLibraryHTTP(pool, id, head, headLen, body, bodyLen, timeoutKind, timeoutMs)
}

@_cdecl("test_library_http_cancel")
public func testLibraryHttpCancel(_ pool: UnsafeMutableRawPointer?, _ id: UInt64) {
  cancelLibraryHTTP(pool, id)
}

@_cdecl("test_library_http_close")
public func testLibraryHttpClose(_ pool: UnsafeMutableRawPointer?) {
  closeLibraryHTTP(pool)
}
"#,
    )
    .unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dylib = dir.join("library_http.dylib");
    let cache = manifest.join("../target/swift-cache");
    let out = Command::new("xcrun")
        .args([
            "swiftc",
            "-emit-library",
            "-parse-as-library",
            "-module-name",
            "LibraryHttpCheck",
            "-import-objc-header",
            header.to_str().unwrap(),
            "-module-cache-path",
            cache.to_str().unwrap(),
            "-o",
            dylib.to_str().unwrap(),
            manifest
                .join("native-views/LibraryHttp.swift")
                .to_str()
                .unwrap(),
            bridge.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "swiftc failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let path = CString::new(dylib.to_str().unwrap()).unwrap();
    // SAFETY: We just built `dylib` in `dir`; keep the handle loaded for the test binary.
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW) };
    assert!(!handle.is_null(), "dlopen failed");
    let sym = |name: &str| {
        let c = CString::new(name).unwrap();
        let ptr = unsafe { libc::dlsym(handle, c.as_ptr()) };
        assert!(!ptr.is_null(), "missing symbol {name}");
        ptr
    };
    let open: OpenPool = unsafe { std::mem::transmute(sym("test_library_http_open")) };
    let open_short: OpenPool =
        unsafe { std::mem::transmute(sym("test_library_http_open_short_idle")) };
    let start: StartHop = unsafe { std::mem::transmute(sym("test_library_http_start")) };
    let cancel: CancelHop = unsafe { std::mem::transmute(sym("test_library_http_cancel")) };
    let close: ClosePool = unsafe { std::mem::transmute(sym("test_library_http_close")) };
    SwiftHooks {
        default: Hooks {
            open,
            start,
            cancel,
            close,
        },
        short_idle: Hooks {
            open: open_short,
            start,
            cancel,
            close,
        },
    }
}

#[test]
fn live_url_session_pool_verifies_reuse_redirects_writes_and_timeouts() {
    let hooks = load_swift_hooks();
    verify_pooled_200_concurrent_and_large_reply(&hooks);
    verify_redirects_and_write_at_most_once(&hooks);
    verify_timeouts_idle_vs_trickle_vs_limit_vs_none(&hooks);
}

fn read_http_request(
    reader: &mut BufReader<TcpStream>,
) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let mut headers = Vec::new();
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).ok()?;
        let h = h.trim_end_matches(['\r', '\n']);
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let v = v.trim().to_owned();
            if k.eq_ignore_ascii_case("content-length") {
                len = v.parse().unwrap_or(0);
            }
            headers.push((k.trim().to_owned(), v));
        }
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut body).ok()?;
    }
    Some((method, path, headers, body))
}

fn verify_pooled_200_concurrent_and_large_reply(hooks: &SwiftHooks) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let accepted = Arc::new(AtomicUsize::new(0));
    let served = Arc::new(AtomicUsize::new(0));
    let s_stop = stop.clone();
    let s_acc = accepted.clone();
    let s_srv = served.clone();
    let held = Arc::new(std::sync::Barrier::new(100));
    let server = std::thread::spawn(move || {
        while !s_stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    s_acc.fetch_add(1, Ordering::SeqCst);
                    let s_srv = s_srv.clone();
                    let s_held = held.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        while let Some((_, path, _, _)) = read_http_request(&mut reader) {
                            s_srv.fetch_add(1, Ordering::SeqCst);
                            if path == "/held" {
                                // Answers once 100 requests wait here together.
                                s_held.wait();
                                let reply = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
                                if writer.write_all(reply.as_bytes()).is_err() {
                                    break;
                                }
                            } else if path == "/big" {
                                let big = vec![b'A'; (16 << 20) + 8192];
                                let head = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                                    big.len()
                                );
                                if writer.write_all(head.as_bytes()).is_err()
                                    || writer.write_all(&big).is_err()
                                {
                                    break;
                                }
                            } else if path == "/cookies" {
                                let reply = "HTTP/1.1 200 OK\r\nSet-Cookie: a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT\r\nSet-Cookie: b=2; Path=/\r\nContent-Length: 2\r\n\r\nok";
                                if writer.write_all(reply.as_bytes()).is_err() {
                                    break;
                                }
                            } else {
                                let reply = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{path}",
                                    path.len()
                                );
                                if writer.write_all(reply.as_bytes()).is_err() {
                                    break;
                                }
                            }
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });

    let client = hooks.default.open_client().unwrap();
    let (tx, rx) = mpsc::channel();
    for i in 0..200u64 {
        let tx = tx.clone();
        client.start(
            i + 1,
            HopRequest {
                url: format!("http://127.0.0.1:{port}/r/{i}"),
                origin: Origin::new("http", "127.0.0.1", port),
                method: HttpMethod::Get,
                headers: Vec::new(),
                body: Vec::new(),
                timeout: HopTimeout::Idle,
                writes: false,
                tag: 0,
            },
            Box::new(move |res| {
                let _ = tx.send((i, res));
            }),
        );
    }
    for _ in 0..200 {
        let (i, res) = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        let reply = res.unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, format!("/r/{i}").as_bytes());
    }
    let conns = accepted.load(Ordering::SeqCst);
    assert!(
        conns <= 100,
        "expected connection reuse across 200 requests, opened {conns} TCP sockets"
    );

    // Slow replies of an HTTP/1.1 server do not hold up other requests.
    let (tx, rx) = mpsc::channel();
    for id in 400..500 {
        let tx = tx.clone();
        client.start(
            id,
            HopRequest {
                url: format!("http://127.0.0.1:{port}/held"),
                origin: Origin::new("http", "127.0.0.1", port),
                method: HttpMethod::Get,
                headers: Vec::new(),
                body: Vec::new(),
                timeout: HopTimeout::Idle,
                writes: false,
                tag: 0,
            },
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
    }
    for _ in 0..100 {
        let reply = rx.recv_timeout(Duration::from_secs(4)).unwrap().unwrap();
        assert_eq!(reply.status, 200);
    }

    // >16 MiB reply succeeds without truncation.
    let (tx, rx) = mpsc::channel();
    client.start(
        300,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/big"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Get,
            headers: Vec::new(),
            body: Vec::new(),
            timeout: HopTimeout::None,
            writes: false,
            tag: 0,
        },
        Box::new(move |res| {
            let _ = tx.send(res);
        }),
    );
    let big = rx.recv_timeout(Duration::from_secs(15)).unwrap().unwrap();
    assert_eq!(big.status, 200);
    assert_eq!(big.body.len(), (16 << 20) + 8192);

    // Multiple Set-Cookie headers with Expires commas arrive split cleanly.
    let (tx, rx) = mpsc::channel();
    client.start(
        301,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/cookies"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Get,
            headers: Vec::new(),
            body: Vec::new(),
            timeout: HopTimeout::Idle,
            writes: false,
            tag: 0,
        },
        Box::new(move |res| {
            let _ = tx.send(res);
        }),
    );
    let cookies_reply = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let cookies: Vec<_> = cookies_reply
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(
        cookies,
        vec!["a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT", "b=2; Path=/"]
    );

    drop(client);
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}

fn verify_redirects_and_write_at_most_once(hooks: &SwiftHooks) {
    let listener_a = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port_a = listener_a.local_addr().unwrap().port();
    let listener_b = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port_b = listener_b.local_addr().unwrap().port();
    let b_hits = Arc::new(AtomicUsize::new(0));
    let b_auth = Arc::new(Mutex::new(None::<String>));

    let b_hits_s = b_hits.clone();
    let b_auth_s = b_auth.clone();
    listener_b.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_b = stop.clone();
    let server_b = std::thread::spawn(move || {
        while !stop_b.load(Ordering::Relaxed) {
            match listener_b.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let mut writer = stream.try_clone().unwrap();
                    let mut reader = BufReader::new(stream);
                    if let Some((_, _, headers, _)) = read_http_request(&mut reader) {
                        b_hits_s.fetch_add(1, Ordering::SeqCst);
                        *b_auth_s.lock().unwrap() = headers
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                            .map(|(_, v)| v.clone());
                        let _ = writer.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nfinal",
                        );
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });

    let write_hits = Arc::new(Mutex::new(BTreeMap::<String, usize>::new()));
    let write_hits_s = write_hits.clone();
    listener_a.set_nonblocking(true).unwrap();
    let stop_a = stop.clone();
    let server_a = std::thread::spawn(move || {
        while !stop_a.load(Ordering::Relaxed) {
            match listener_a.accept() {
                Ok((stream, _)) => {
                    let wh = write_hits_s.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        while let Some((method, path, _, _)) = read_http_request(&mut reader) {
                            if path == "/redirect" {
                                let reply = format!(
                                    "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port_b}/final\r\nContent-Length: 0\r\n\r\n"
                                );
                                if writer.write_all(reply.as_bytes()).is_err() {
                                    break;
                                }
                            } else if path == "/warm" {
                                if writer
                                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nwarm")
                                    .is_err()
                                {
                                    break;
                                }
                            } else if path.starts_with("/drop/") {
                                *wh.lock().unwrap().entry(path).or_default() += 1;
                                // Close the reused keep-alive connection without sending a reply.
                                break;
                            } else {
                                let _ = writer.write_all(
                                    format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{method}",
                                        method.len()
                                    )
                                    .as_bytes(),
                                );
                            }
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });

    let client = hooks.default.open_client().unwrap();

    // 1. Direct client returns 302 without following redirect to server B.
    let (tx, rx) = mpsc::channel();
    client.start(
        1,
        HopRequest {
            url: format!("http://127.0.0.1:{port_a}/redirect"),
            origin: Origin::new("http", "127.0.0.1", port_a),
            method: HttpMethod::Get,
            headers: vec![("authorization".into(), "Bearer secret".into())],
            body: Vec::new(),
            timeout: HopTimeout::Idle,
            writes: false,
            tag: 0,
        },
        Box::new(move |res| {
            let _ = tx.send(res);
        }),
    );
    let r = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(r.status, 302);
    assert_eq!(b_hits.load(Ordering::SeqCst), 0);

    // 2. Through HttpExchange with both origins granted, redirect runs on the same client and
    // strips cross-origin Authorization.
    let grants =
        format!("net.fetch http://127.0.0.1:{port_a}\nnet.fetch http://127.0.0.1:{port_b}");
    let policy = AppGrantPolicy {
        app: GrantSet::parse(&grants).unwrap(),
        ..AppGrantPolicy::empty()
    }
    .resolve(&Default::default())
    .unwrap();
    let session = CapSecSession::new(Arc::new(policy));
    let mut exchange = HttpExchange::new(
        session,
        exact_grants::policy::APP_PRINCIPAL,
        format!("http://127.0.0.1:{port_a}/redirect"),
        "GET",
        vec![("authorization".into(), "Bearer secret".into())],
        Vec::new(),
        None,
        HopTimeout::Idle,
    )
    .unwrap();
    let mut next_id = 10u64;
    let final_reply = loop {
        let admitted = exchange.next_hop().unwrap();
        let (tx, rx) = mpsc::channel();
        next_id += 1;
        client.start(
            next_id,
            admitted.request.clone(),
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
        let reply = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        match exchange.finish_hop(admitted, reply).unwrap() {
            HopOutcome::Complete(reply) => break reply,
            HopOutcome::Redirect => continue,
        }
    };
    assert_eq!(final_reply.status, 200);
    assert_eq!(final_reply.body, b"final");
    assert_eq!(b_hits.load(Ordering::SeqCst), 1);
    assert_eq!(*b_auth.lock().unwrap(), None);

    // 3. Writes over a reused connection closed by the server are never retried.
    for (idx, (method, body)) in [
        (HttpMethod::Post, b"payload".as_slice()),
        (HttpMethod::Post, b"".as_slice()),
        (HttpMethod::Put, b"payload".as_slice()),
        (HttpMethod::Put, b"".as_slice()),
        (HttpMethod::Patch, b"p".as_slice()),
        (HttpMethod::Delete, b"".as_slice()),
    ]
    .into_iter()
    .enumerate()
    {
        // Warm a pooled keep-alive connection.
        let (tx, rx) = mpsc::channel();
        client.start(
            100 + idx as u64 * 2,
            HopRequest {
                url: format!("http://127.0.0.1:{port_a}/warm"),
                origin: Origin::new("http", "127.0.0.1", port_a),
                method: HttpMethod::Get,
                headers: Vec::new(),
                body: Vec::new(),
                timeout: HopTimeout::Idle,
                writes: false,
                tag: 0,
            },
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap()
                .status,
            200
        );

        let path = format!("/drop/{idx}-{}", method.as_str());
        let (tx, rx) = mpsc::channel();
        client.start(
            101 + idx as u64 * 2,
            HopRequest {
                url: format!("http://127.0.0.1:{port_a}{path}"),
                origin: Origin::new("http", "127.0.0.1", port_a),
                method,
                headers: Vec::new(),
                body: body.to_vec(),
                timeout: HopTimeout::Idle,
                writes: true,
                tag: 0,
            },
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
        let outcome = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(outcome.is_err(), "expected error for dropped {path}");
        assert_eq!(
            write_hits.lock().unwrap().get(&path).copied(),
            Some(1),
            "write {path} was retried!"
        );
    }

    drop(client);
    stop.store(true, Ordering::Relaxed);
    server_a.join().unwrap();
    server_b.join().unwrap();
}

fn verify_timeouts_idle_vs_trickle_vs_limit_vs_none(hooks: &SwiftHooks) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_s = stop.clone();
    let server = std::thread::spawn(move || {
        while !stop_s.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        if let Some((_, path, _, _)) = read_http_request(&mut reader) {
                            if path == "/silent" {
                                std::thread::sleep(Duration::from_millis(700));
                                let _ = writer.write_all(
                                    b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nlate",
                                );
                            } else if path == "/trickle" {
                                if writer
                                    .write_all(
                                        b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n",
                                    )
                                    .is_ok()
                                {
                                    for _ in 0..5 {
                                        std::thread::sleep(Duration::from_millis(150));
                                        if writer.write_all(b"abcd").is_err() {
                                            break;
                                        }
                                        let _ = writer.flush();
                                    }
                                }
                            }
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });

    // Pool with 400 ms idle timeout.
    let client = hooks.short_idle.open_client().unwrap();
    let send = |id: u64, path: &str, timeout: HopTimeout| {
        let (tx, rx) = mpsc::channel();
        let t0 = Instant::now();
        client.start(
            id,
            HopRequest {
                url: format!("http://127.0.0.1:{port}{path}"),
                origin: Origin::new("http", "127.0.0.1", port),
                method: HttpMethod::Get,
                headers: Vec::new(),
                body: Vec::new(),
                timeout,
                writes: false,
                tag: 0,
            },
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
        let res = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        (res, t0.elapsed())
    };

    // 1. Default Idle (400 ms) ends a 700 ms silent server early.
    let (res, elapsed) = send(1, "/silent", HopTimeout::Idle);
    assert!(res.is_err(), "idle timeout did not end silent request");
    assert!(elapsed < Duration::from_millis(1500), "elapsed={elapsed:?}");

    // 2. Default Idle (400 ms) allows a 750 ms trickling transfer (150 ms between chunks).
    let (res, _) = send(2, "/trickle", HopTimeout::Idle);
    let reply = res.expect("idle timeout should not kill an active trickling transfer");
    assert_eq!(reply.body.len(), 20);

    // 3. Explicit LimitMs(350) ends even the active trickling transfer.
    let (res, elapsed) = send(3, "/trickle", HopTimeout::LimitMs(350));
    assert!(res.is_err(), "total limit did not end trickling transfer");
    assert!(elapsed < Duration::from_millis(700), "elapsed={elapsed:?}");

    // 4. HopTimeout::None waits out the 700 ms silent server despite the 400 ms idle default.
    let (res, _) = send(4, "/silent", HopTimeout::None);
    let reply = res.expect("no-timeout request should survive past idle default");
    assert_eq!(reply.body, b"late");

    drop(client);
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}
