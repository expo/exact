//! Live pooled HTTP client verification on Linux (`libsoup-3.0`) and Windows (async `WinHTTP`).
use super::*;
use exact_grants::{policy::AppGrantPolicy, GrantSet, HttpMethod, Origin};
use exact_service_authority::CapSecSession;
use exact_service_http::{HopOutcome, HopRequest, HopTimeout, HttpExchange};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Mutex,
    },
    time::{Duration, Instant},
};

fn open_default() -> Arc<dyn AsyncHttpClient> {
    open_client().expect("open default pooled client")
}

fn open_short_idle(ms: u64) -> Arc<dyn AsyncHttpClient> {
    #[cfg(target_os = "linux")]
    {
        soup::open_with_options(None, ms).expect("open short-idle soup client")
    }
    #[cfg(target_os = "windows")]
    {
        winhttp::open_with_options(None, ms as i32).expect("open short-idle winhttp client")
    }
}

#[test]
fn live_desktop_pool_verifies_reuse_redirects_writes_timeouts_and_cancel() {
    verify_pooled_200_concurrent_large_reply_and_cookies();
    verify_redirects_and_write_at_most_once();
    verify_timeouts_idle_vs_trickle_vs_limit_vs_none();
    verify_cancel_and_independent_pools();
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

fn verify_pooled_200_concurrent_large_reply_and_cookies() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let accepted = Arc::new(AtomicUsize::new(0));
    let s_stop = stop.clone();
    let s_acc = accepted.clone();
    let held = Arc::new(std::sync::Barrier::new(100));
    let server = std::thread::spawn(move || {
        while !s_stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    s_acc.fetch_add(1, Ordering::SeqCst);
                    let s_held = held.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        while let Some((_, path, _, _)) = read_http_request(&mut reader) {
                            if path == "/held" {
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

    let client = open_default();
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
        let (i, res) = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        let reply = res.unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, format!("/r/{i}").as_bytes());
    }
    let conns = accepted.load(Ordering::SeqCst);
    assert!(
        conns <= 100,
        "expected connection reuse across 200 requests, opened {conns} TCP sockets"
    );

    // 100 slow HTTP/1.1 replies must all be in flight at once.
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
        let reply = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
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

    // Multiple Set-Cookie headers with Expires commas arrive uncorrupted.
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

fn verify_redirects_and_write_at_most_once() {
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

    let client = open_default();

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

    // 2. Through HttpExchange, redirect runs on the same pool and strips Authorization.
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

    // 2b. Normal non-empty POST/PUT writes succeed on both hosts (regression guard against
    // false-positive write-retry aborts when headers and body fire separate send notifications).
    for (idx, method) in [HttpMethod::Post, HttpMethod::Put].into_iter().enumerate() {
        let (tx, rx) = mpsc::channel();
        client.start(
            50 + idx as u64,
            HopRequest {
                url: format!("http://127.0.0.1:{port_a}/echo-method"),
                origin: Origin::new("http", "127.0.0.1", port_a),
                method,
                headers: vec![("content-type".into(), "text/plain".into())],
                body: b"non-empty-payload".to_vec(),
                timeout: HopTimeout::Idle,
                writes: true,
                tag: 0,
            },
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
        let reply = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, method.as_str().as_bytes());
    }

    // 3. Writes over a reused connection closed by the server are never retried.
    for (idx, (method, body)) in [
        (HttpMethod::Post, b"payload".as_slice()),
        (HttpMethod::Post, b"".as_slice()),
        (HttpMethod::Put, b"payload".as_slice()),
        (HttpMethod::Put, b"".as_slice()),
        (HttpMethod::Patch, b"p".as_slice()),
        (HttpMethod::Patch, b"".as_slice()),
        (HttpMethod::Delete, b"d".as_slice()),
        (HttpMethod::Delete, b"".as_slice()),
    ]
    .into_iter()
    .enumerate()
    {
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

/// `abcdefghij` 200 times.
const GZIP: &[u8] = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\x4b\x4c\x4a\x4e\x49\x4d\x4b\xcf\xc8\xcc\x4a\x1c\x65\x8d\xb2\x46\x59\xa3\xac\x51\xd6\x28\x6b\x94\x35\x44\x59\x00\x98\xfd\x6d\x5d\xd0\x07\x00\x00";

fn verify_timeouts_idle_vs_trickle_vs_limit_vs_none() {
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
                                std::thread::sleep(Duration::from_millis(800));
                                let _ = writer.write_all(
                                    b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nlate",
                                );
                            } else if path == "/cut" {
                                let _ = writer.write_all(
                                    b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\nabcd",
                                );
                            } else if path == "/cut-chunk" {
                                let _ = writer.write_all(
                                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n",
                                );
                            } else if path == "/cut-gzip" || path == "/whole-gzip" {
                                let sent = match path.as_str() {
                                    "/cut-gzip" => GZIP.len() / 2,
                                    _ => GZIP.len(),
                                };
                                let head = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
                                    GZIP.len()
                                );
                                let _ = writer.write_all(head.as_bytes());
                                let _ = writer.write_all(&GZIP[..sent]);
                            } else if path == "/trickle" {
                                if writer
                                    .write_all(
                                        b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n",
                                    )
                                    .is_ok()
                                {
                                    for _ in 0..5 {
                                        std::thread::sleep(Duration::from_millis(160));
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

    let client = open_short_idle(450);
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

    // 1. Default Idle (450 ms) ends an 800 ms silent server early.
    let (res, elapsed) = send(1, "/silent", HopTimeout::Idle);
    assert!(res.is_err(), "idle timeout did not end silent request");
    assert!(elapsed < Duration::from_millis(1500), "elapsed={elapsed:?}");

    // 2. Default Idle (450 ms) allows an 800 ms trickling transfer (160 ms between chunks).
    let (res, _) = send(2, "/trickle", HopTimeout::Idle);
    let reply = res.expect("idle timeout should not kill an active trickling transfer");
    assert_eq!(reply.body.len(), 20);

    // 3. Explicit LimitMs(350) ends even the active trickling transfer.
    let (res, elapsed) = send(3, "/trickle", HopTimeout::LimitMs(350));
    assert!(res.is_err(), "total limit did not end trickling transfer");
    assert!(elapsed < Duration::from_millis(900), "elapsed={elapsed:?}");

    // 4. HopTimeout::None waits out the 800 ms silent server despite the 450 ms idle default.
    let (res, _) = send(4, "/silent", HopTimeout::None);
    let reply = res.expect("no-timeout request should survive past idle default");
    assert_eq!(reply.body, b"late");

    // 5. A reply that ends before its declared length, or before its last chunk, is a failure.
    for (id, path) in [(5, "/cut"), (6, "/cut-chunk"), (7, "/cut-gzip")] {
        let (res, _) = send(id, path, HopTimeout::Idle);
        if let Ok(reply) = res {
            let (status, headers) = (reply.status, reply.headers);
            panic!(
                "{path} passed for a whole reply: {status} {headers:?} {} bytes",
                reply.body.len()
            );
        }
    }
    let (res, _) = send(8, "/whole-gzip", HopTimeout::Idle);
    assert_eq!(res.unwrap().body, b"abcdefghij".repeat(200));

    drop(client);
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}

fn verify_cancel_and_independent_pools() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(AtomicUsize::new(0));
    let closed = Arc::new(AtomicUsize::new(0));
    let s_stop = stop.clone();
    let s_seen = seen.clone();
    let s_closed = closed.clone();
    let server = std::thread::spawn(move || {
        while !s_stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let s_stop = s_stop.clone();
                    let s_seen = s_seen.clone();
                    let s_closed = s_closed.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        if let Some((_, path, _, _)) = read_http_request(&mut reader) {
                            if path == "/hang" {
                                s_seen.fetch_add(1, Ordering::SeqCst);
                                let raw = reader.into_inner();
                                let _ = raw.set_read_timeout(Some(Duration::from_millis(30)));
                                let mut probe = [0u8; 16];
                                let deadline = Instant::now() + Duration::from_secs(10);
                                let mut sock = raw;
                                while Instant::now() < deadline && !s_stop.load(Ordering::Relaxed) {
                                    match sock.read(&mut probe) {
                                        Ok(0) => {
                                            s_closed.fetch_add(1, Ordering::SeqCst);
                                            return;
                                        }
                                        Err(e)
                                            if matches!(
                                                e.kind(),
                                                std::io::ErrorKind::WouldBlock
                                                    | std::io::ErrorKind::TimedOut
                                            ) => {}
                                        Err(_) => {
                                            s_closed.fetch_add(1, Ordering::SeqCst);
                                            return;
                                        }
                                        Ok(_) => {}
                                    }
                                }
                            } else {
                                let _ = writer.write_all(
                                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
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

    // Two independent pools (P12): cancelling/dropping one must not affect the other.
    let pool_a = open_default();
    let pool_b = open_default();
    let fired = Arc::new(AtomicBool::new(false));
    let fired_a = fired.clone();
    pool_a.start(
        1,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/hang"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Get,
            headers: Vec::new(),
            body: Vec::new(),
            timeout: HopTimeout::Idle,
            writes: false,
            tag: 0,
        },
        Box::new(move |_| {
            fired_a.store(true, Ordering::SeqCst);
        }),
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    while seen.load(Ordering::SeqCst) < 1 {
        assert!(
            Instant::now() < deadline,
            "hang request never reached server"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    pool_a.cancel(1);
    let deadline = Instant::now() + Duration::from_secs(5);
    while closed.load(Ordering::SeqCst) < 1 {
        assert!(
            Instant::now() < deadline,
            "cancelled request socket stayed open"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!fired.load(Ordering::SeqCst), "cancelled callback fired");

    // Pool B stays completely unaffected when Pool A closes.
    drop(pool_a);
    let (tx, rx) = mpsc::channel();
    pool_b.start(
        2,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/ok"),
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
    let reply = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, b"ok");

    drop(pool_b);
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}
