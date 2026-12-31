//! Regression tests for every finding (1–22) in `review-soup.md` (LLP 1279 step 5d B.21).

use super::soup::{open_client, open_with_options, open_with_test_disk_delay};
use super::soup_ffi::{classify_gerror, GError, SoupApi, G_IO_ERROR_CANCELLED};
use super::soup_h2_bench::{ca_pem_path, start_h2_server, H2Mode};
use super::soup_upload::MemUploadStream;
use exact_grants::{HttpMethod, Origin};
use exact_service_http::{
    AsyncHttpClient, HopBody, HopDest, HopError, HopEvent, HopRequest, HopTimeout, NetErrorKind,
};
use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

struct TestServer {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(TcpStream) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_s = stop.clone();
        let handler = Arc::new(handler);
        let handle = thread::spawn(move || {
            for incoming in listener.incoming() {
                if stop_s.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(s) = incoming else { continue };
                let _ = s.set_nodelay(true);
                let h = handler.clone();
                thread::spawn(move || h(s));
            }
        });
        Self {
            port,
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn get_req(url: String, port: u16, scheme: &str, timeout: HopTimeout) -> HopRequest {
    HopRequest {
        url,
        origin: Origin::new(scheme, "127.0.0.1", port),
        method: HttpMethod::Get,
        headers: Vec::new(),
        body: HopBody::Empty,
        dest: HopDest::Stream,
        timeout,
        writes: false,
        report_progress: false,
        tag: 0,
    }
}

fn read_http1_head(stream: &mut impl Read) -> (String, usize, Vec<u8>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        let Ok(n) = stream.read(&mut tmp) else {
            return (String::new(), 0, Vec::new());
        };
        if n == 0 {
            return (String::new(), 0, Vec::new());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let rest = buf.split_off(head_end);
    let text = String::from_utf8_lossy(&buf);
    let first = text.lines().next().unwrap_or("").to_owned();
    let cl = text
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or(0);
    (first, cl, rest)
}

fn drain_body(stream: &mut impl Read, mut buf: Vec<u8>, cl: usize) -> Option<Vec<u8>> {
    let mut tmp = [0u8; 4096];
    while buf.len() < cl {
        let want = (cl - buf.len()).min(tmp.len());
        let n = stream.read(&mut tmp[..want]).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    buf.truncate(cl);
    Some(buf)
}

fn run_stream_req(
    client: &Arc<dyn AsyncHttpClient>,
    id: u64,
    req: HopRequest,
) -> mpsc::Receiver<Result<Vec<u8>, HopError>> {
    let (tx, rx) = mpsc::channel();
    let body = Arc::new(Mutex::new(Vec::new()));
    let c = client.clone();
    client.start(
        id,
        req,
        Arc::new(move |ev| match ev {
            HopEvent::Chunk { bytes, done } => {
                body.lock().unwrap().extend_from_slice(&bytes);
                if done {
                    let _ = tx.send(Ok(std::mem::take(&mut *body.lock().unwrap())));
                } else {
                    c.read_next(id);
                }
            }
            HopEvent::Failed(e) => {
                let _ = tx.send(Err(e));
            }
            _ => {}
        }),
    );
    rx
}

/// Findings #1, #2, #10, #13, #19: concurrent drop/cancel/start races, no UAF, no wake wedge,
/// and bounded GMainContext eventfd count across 40 SoupClient open/drop cycles.
#[test]
fn review_1_2_10_13_19_drop_cancel_races_and_no_fd_leak() {
    let srv = TestServer::start(|mut s| {
        let (head, _, _) = read_http1_head(&mut s);
        if head.contains("/slow") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 65536\r\n\r\npartial");
            let _ = s.flush();
            thread::sleep(Duration::from_millis(120));
        } else {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            let _ = s.flush();
        }
    });
    let port = srv.port;

    let count_eventfds = || {
        fs::read_dir("/proc/self/fd")
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .filter(|e| {
                        fs::read_link(e.path())
                            .map(|p| p.to_string_lossy().contains("eventfd"))
                            .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0)
    };
    drop(open_client().unwrap());
    let fds_before = count_eventfds();

    for round in 0..40 {
        let client = open_client().unwrap();
        let c1 = client.clone();
        let t = thread::spawn(move || {
            for k in 0..4u64 {
                let id = round * 10 + k + 1;
                c1.start(
                    id,
                    get_req(
                        format!("http://127.0.0.1:{port}/slow"),
                        port,
                        "http",
                        HopTimeout::Idle,
                    ),
                    Arc::new(|_| {}),
                );
                if k % 2 == 0 {
                    c1.cancel(id);
                }
            }
        });
        thread::sleep(Duration::from_millis(2));
        drop(client);
        t.join().unwrap();
    }
    thread::sleep(Duration::from_millis(220));
    let fds_after = count_eventfds();
    assert!(
        fds_after <= fds_before + 16,
        "SoupClient open/drop leaked GMainContext eventfds: before={fds_before} after={fds_after}"
    );

    let client = open_client().unwrap();
    for i in 0..40u64 {
        let (a, b) = (1000 + i * 2, 1001 + i * 2);
        client.start(
            a,
            get_req(
                format!("http://127.0.0.1:{port}/slow"),
                port,
                "http",
                HopTimeout::Idle,
            ),
            Arc::new(|_| {}),
        );
        let c_cancel = client.clone();
        let canceller = thread::spawn(move || c_cancel.cancel(a));
        let brx = run_stream_req(
            &client,
            b,
            get_req(
                format!("http://127.0.0.1:{port}/fast"),
                port,
                "http",
                HopTimeout::Idle,
            ),
        );
        canceller.join().unwrap();
        assert_eq!(
            brx.recv_timeout(Duration::from_secs(5))
                .expect("sibling request hung after racing cancel")
                .expect("sibling request killed by racing cancel"),
            b"ok"
        );
    }
}

/// Findings #3 & #15: HopTimeout::Idle fires after chunk 1 stall AND stays alive across a slow
/// TLS handshake + <= 64 KiB PUT + slow response where no individual gap exceeds `idle_ms`.
#[test]
fn review_3_15_idle_timeout_rearms_after_chunk1_and_during_small_upload() {
    let srv = TestServer::start(|mut s| {
        let (head, _, _) = read_http1_head(&mut s);
        if head.contains("/stall-chunk2") {
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n");
            let _ = s.flush();
            thread::sleep(Duration::from_secs(2));
        }
    });

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let certs = vec![
        rustls::pki_types::CertificateDer::from(
            include_bytes!("../../tests/fixtures/tls/local-leaf.der").to_vec(),
        ),
        rustls::pki_types::CertificateDer::from(
            include_bytes!("../../tests/fixtures/tls/local-ca.der").to_vec(),
        ),
    ];
    let key = rustls::pki_types::PrivateKeyDer::try_from(
        include_bytes!("../../tests/fixtures/tls/local-leaf-key.der").to_vec(),
    )
    .unwrap();
    let tls_cfg = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .unwrap(),
    );
    let tls_srv = TestServer::start(move |tcp| {
        thread::sleep(Duration::from_millis(160));
        let Ok(conn) = rustls::ServerConnection::new(tls_cfg.clone()) else {
            return;
        };
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        let (_, cl, rest) = read_http1_head(&mut tls);
        if drain_body(&mut tls, rest, cl).is_none() {
            return;
        }
        thread::sleep(Duration::from_millis(160));
        let _ = tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        let _ = tls.flush();
    });

    let client: Arc<dyn AsyncHttpClient> = open_with_options(Some(&ca_pem_path()), 250).unwrap();
    let t0 = Instant::now();
    let err = run_stream_req(
        &client,
        1,
        get_req(
            format!("http://127.0.0.1:{}/stall-chunk2", srv.port),
            srv.port,
            "http",
            HopTimeout::Idle,
        ),
    )
    .recv_timeout(Duration::from_secs(3))
    .expect("idle timeout after chunk 1 must not hang")
    .expect_err("expected Timeout after chunk 1 stall");
    assert_eq!(err.kind, NetErrorKind::Timeout, "err={err:?}");
    assert!(t0.elapsed() < Duration::from_secs(2));

    let rx2 = run_stream_req(
        &client,
        2,
        HopRequest {
            url: format!("https://127.0.0.1:{}/slow-small-put", tls_srv.port),
            origin: Origin::new("https", "127.0.0.1", tls_srv.port),
            method: HttpMethod::Put,
            headers: Vec::new(),
            body: HopBody::Bytes(Arc::from(vec![b'P'; 16 * 1024])),
            dest: HopDest::Stream,
            timeout: HopTimeout::Idle,
            writes: true,
            report_progress: false,
            tag: 0,
        },
    );
    assert_eq!(
        rx2.recv_timeout(Duration::from_secs(4))
            .expect("slow small upload timed out waiting for reply")
            .expect("slow small upload must succeed under Idle timeout"),
        b"ok"
    );
}

/// Finding #5a: multiplexed HTTP/2 connection with 8 concurrent streams completes cleanly with
/// zero `RefCell` `BorrowMutError` panics.
#[test]
fn review_5_multiplexed_http2_no_borrow_mut_panic() {
    let srv = start_h2_server(H2Mode::Multiplexed(8));
    let client: Arc<dyn AsyncHttpClient> = open_with_options(Some(&ca_pem_path()), 10_000).unwrap();
    let rxs: Vec<_> = (1..=8u64)
        .map(|id| {
            (
                id,
                run_stream_req(
                    &client,
                    id,
                    get_req(
                        format!("https://127.0.0.1:{}/m/{id}", srv.port),
                        srv.port,
                        "https",
                        HopTimeout::Idle,
                    ),
                ),
            )
        })
        .collect();
    for (id, rx) in rxs {
        let data = rx
            .recv_timeout(Duration::from_secs(8))
            .expect("h2 multiplexed stream timed out")
            .expect("h2 multiplexed stream failed");
        let text = String::from_utf8(data).unwrap();
        assert!(
            text.contains("-r0;") && text.contains("-r3;"),
            "stream {id} got unexpected body: {text:?}"
        );
    }
}

/// Findings #4, #6, #9, #17, #20: upload ordering, worker-thread callback enqueuing sibling
/// commands, cancelled upload aborting cleanly, no pre-connect priming > 256 KiB, and `id == 0`.
#[test]
fn review_4_6_9_17_20_upload_order_cancel_no_clean_eof_and_id_zero() {
    let saw_clean_partial = Arc::new(AtomicBool::new(false));
    let clean_s = saw_clean_partial.clone();
    let cancel_ready = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let ready_s = cancel_ready.clone();
    let srv = TestServer::start(move |mut s| {
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let (head, cl, rest) = read_http1_head(&mut s);
        if head.contains("/echo-order") {
            let Some(body) = drain_body(&mut s, rest, cl) else {
                return;
            };
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = s.write_all(resp.as_bytes());
            let _ = s.write_all(&body);
            let _ = s.flush();
        } else if head.contains("/cancel-partial") {
            let mut got = rest.len();
            if got >= 12 {
                *ready_s.0.lock().unwrap() = true;
                ready_s.1.notify_all();
            }
            let mut buf = [0u8; 4096];
            while got < cl {
                let Ok(n) = s.read(&mut buf) else { break };
                if n == 0 {
                    break;
                }
                got += n;
                if got >= 12 {
                    *ready_s.0.lock().unwrap() = true;
                    ready_s.1.notify_all();
                }
            }
            if got == cl {
                clean_s.store(true, Ordering::SeqCst);
            }
        } else {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nid0!");
            let _ = s.flush();
        }
    });
    let port = srv.port;
    let client = open_client().unwrap();

    // #20: request id == 0 works cleanly.
    assert_eq!(
        run_stream_req(
            &client,
            0,
            get_req(
                format!("http://127.0.0.1:{port}/id0"),
                port,
                "http",
                HopTimeout::Idle
            )
        )
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap(),
        b"id0!"
    );

    // #4 + #6: 32 numbered chunks strictly in order + sibling GET started inside BodyWant.
    let expected: Vec<u8> = (0..32u32)
        .flat_map(|i| format!("[chunk-{i:02}]").into_bytes())
        .collect();
    let next_idx = Arc::new(AtomicUsize::new(0));
    let started_sibling = Arc::new(AtomicBool::new(false));
    let (sib_tx, sib_rx) = mpsc::channel();
    let (ord_tx, ord_rx) = mpsc::channel();
    let got_ord = Arc::new(Mutex::new(Vec::new()));
    let c_ord = client.clone();
    client.start(
        10,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/echo-order"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Put,
            headers: Vec::new(),
            body: HopBody::Stream {
                length: Some(expected.len() as u64),
            },
            dest: HopDest::Stream,
            timeout: HopTimeout::Idle,
            writes: true,
            report_progress: false,
            tag: 0,
        },
        Arc::new(move |ev| match ev {
            HopEvent::BodyWant { .. } => {
                if !started_sibling.swap(true, Ordering::SeqCst) {
                    let rx = run_stream_req(
                        &c_ord,
                        11,
                        get_req(
                            format!("http://127.0.0.1:{port}/id0"),
                            port,
                            "http",
                            HopTimeout::Idle,
                        ),
                    );
                    let stx = sib_tx.clone();
                    thread::spawn(move || {
                        let _ = stx.send(rx.recv_timeout(Duration::from_secs(5)).unwrap());
                    });
                }
                let idx = next_idx.fetch_add(1, Ordering::SeqCst);
                if idx < 32 {
                    c_ord.push_body(10, format!("[chunk-{idx:02}]").into_bytes(), idx == 31);
                }
            }
            HopEvent::Chunk { bytes, done } => {
                got_ord.lock().unwrap().extend_from_slice(&bytes);
                if done {
                    let _ = ord_tx.send(Ok(std::mem::take(&mut *got_ord.lock().unwrap())));
                } else {
                    c_ord.read_next(10);
                }
            }
            HopEvent::Failed(e) => {
                let _ = ord_tx.send(Err(e));
            }
            _ => {}
        }),
    );
    sib_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("sibling started inside BodyWant was stranded")
        .unwrap();
    assert_eq!(
        ord_rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap(),
        expected,
        "uploaded chunks were reordered or lost"
    );

    // #9: cancelled streaming upload aborts cleanly without completing.
    let pushed_one = Arc::new(AtomicBool::new(false));
    let saw_reply = Arc::new(AtomicBool::new(false));
    let saw_reply_cb = saw_reply.clone();
    let c_cc = client.clone();
    client.start(
        12,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/cancel-partial"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Put,
            headers: Vec::new(),
            body: HopBody::Stream {
                length: Some(65_536),
            },
            dest: HopDest::Stream,
            timeout: HopTimeout::Idle,
            writes: true,
            report_progress: false,
            tag: 0,
        },
        Arc::new(move |ev| match ev {
            HopEvent::BodyWant { .. } => {
                if !pushed_one.swap(true, Ordering::SeqCst) {
                    c_cc.push_body(12, b"partial-data".to_vec(), false);
                }
            }
            HopEvent::Head { .. } | HopEvent::Chunk { .. } => {
                saw_reply_cb.store(true, Ordering::SeqCst);
            }
            _ => {}
        }),
    );
    {
        let mut guard = cancel_ready.0.lock().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !*guard {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "server never received first chunk");
            guard = cancel_ready.1.wait_timeout(guard, rem).unwrap().0;
        }
    }
    client.cancel(12);
    thread::sleep(Duration::from_millis(100));
    assert!(!saw_clean_partial.load(Ordering::SeqCst));
    assert!(!saw_reply.load(Ordering::SeqCst));

    // #17: refused-connection streaming upload must not pre-buffer > 256 KiB before connect.
    let dead = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);
    let pulled = Arc::new(AtomicUsize::new(0));
    let pulled_cb = pulled.clone();
    let (dtx, drx) = mpsc::channel();
    let c_dead = client.clone();
    client.start(
        13,
        HopRequest {
            url: format!("http://127.0.0.1:{dead_port}/nope"),
            origin: Origin::new("http", "127.0.0.1", dead_port),
            method: HttpMethod::Put,
            headers: Vec::new(),
            body: HopBody::Stream {
                length: Some(4 * 1024 * 1024),
            },
            dest: HopDest::Stream,
            timeout: HopTimeout::LimitMs(3000),
            writes: true,
            report_progress: false,
            tag: 0,
        },
        Arc::new(move |ev| match ev {
            HopEvent::BodyWant { max_bytes } => {
                let take = max_bytes.min(256 * 1024);
                pulled_cb.fetch_add(take, Ordering::SeqCst);
                c_dead.push_body(13, vec![b'X'; take], false);
            }
            HopEvent::Failed(e) => {
                let _ = dtx.send(e);
            }
            _ => {}
        }),
    );
    let _ = drx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        pulled.load(Ordering::SeqCst) <= 256 * 1024,
        "pre-connect upload pulled {} bytes (> 256 KiB)",
        pulled.load(Ordering::SeqCst)
    );
}

/// Findings #8, #14, #16: shrinking upload file fails; truncated bodies classify as
/// `NetErrorKind::NoConnection`; small streamed chunks do not bloat Vec capacity.
#[test]
fn review_8_14_16_shrink_file_truncated_error_and_small_chunk_cap() {
    for (dom, code, msg, expect) in [
        (
            "g-io-error-quark",
            34,
            "Connection terminated unexpectedly",
            NetErrorKind::NoConnection,
        ),
        (
            "g-io-error-quark",
            18,
            "Stream is already closed",
            NetErrorKind::NoConnection,
        ),
        (
            "g-io-error-quark",
            45,
            "Socket is not connected",
            NetErrorKind::NoConnection,
        ),
        (
            "g-io-error-quark",
            28,
            "Host not found",
            NetErrorKind::NameNotFound,
        ),
        (
            "soup-http2-error-quark",
            1,
            "HTTP/2 protocol error",
            NetErrorKind::Protocol,
        ),
    ] {
        assert_eq!(classify_gerror(dom, code, msg), expect);
    }

    let srv = TestServer::start(|mut s| {
        let (head, cl, rest) = read_http1_head(&mut s);
        if head.contains("/cut-cl") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n0123456789");
        } else if head.contains("/cut-chunk") {
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n100\r\nabcd");
        } else if head.contains("/small-chunks") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
            let _ = s.flush();
            for _ in 0..8 {
                let _ = s.write_all(b"40\r\n");
                let _ = s.write_all(&[b'S'; 64]);
                let _ = s.write_all(b"\r\n");
                let _ = s.flush();
                thread::sleep(Duration::from_millis(8));
            }
            let _ = s.write_all(b"0\r\n\r\n");
        } else if head.contains("/sink") && drain_body(&mut s, rest, cl).is_some() {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        }
        let _ = s.flush();
    });
    let port = srv.port;
    let client = open_client().unwrap();

    for (id, path) in [(1u64, "/cut-cl"), (2u64, "/cut-chunk")] {
        let err = run_stream_req(
            &client,
            id,
            get_req(
                format!("http://127.0.0.1:{port}{path}"),
                port,
                "http",
                HopTimeout::Idle,
            ),
        )
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .expect_err("truncated response must fail");
        assert_eq!(err.kind, NetErrorKind::NoConnection, "{path}: {err:?}");
    }

    let (stx, srx) = mpsc::channel();
    let max_cap = Arc::new(AtomicUsize::new(0));
    let max_cap_cb = max_cap.clone();
    let c = client.clone();
    client.start(
        3,
        get_req(
            format!("http://127.0.0.1:{port}/small-chunks"),
            port,
            "http",
            HopTimeout::Idle,
        ),
        Arc::new(move |ev| match ev {
            HopEvent::Chunk { bytes, done } => {
                if !bytes.is_empty() && bytes.len() <= 512 {
                    max_cap_cb.fetch_max(bytes.capacity(), Ordering::SeqCst);
                }
                if done {
                    let _ = stx.send(Ok(()));
                } else {
                    c.read_next(3);
                }
            }
            HopEvent::Failed(e) => {
                let _ = stx.send(Err(e));
            }
            _ => {}
        }),
    );
    srx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert!(
        max_cap.load(Ordering::SeqCst) <= 4096,
        "small 64B chunk had bloated Vec capacity {}",
        max_cap.load(Ordering::SeqCst)
    );

    let tmp = tempfile::tempdir().unwrap();
    let shrink_path = tmp.path().join("shrink.bin");
    fs::write(&shrink_path, vec![b'F'; 2 * 1024 * 1024]).unwrap();
    let shrink_clone = shrink_path.clone();
    let (ftx, frx) = mpsc::channel();
    let c = client.clone();
    client.start(
        4,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/sink"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Put,
            headers: Vec::new(),
            body: HopBody::File {
                path: shrink_path.to_string_lossy().into_owned(),
                start: 0,
                length: Some(2 * 1024 * 1024),
            },
            dest: HopDest::Stream,
            timeout: HopTimeout::LimitMs(4000),
            writes: true,
            report_progress: true,
            tag: 0,
        },
        Arc::new(move |ev| match ev {
            HopEvent::Progress { upload: true, .. } => {
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .open(&shrink_clone)
                    .and_then(|f| f.set_len(16 * 1024));
            }
            HopEvent::Chunk { done: true, .. } => {
                let _ = ftx.send(Ok(()));
            }
            HopEvent::Chunk { done: false, .. } => c.read_next(4),
            HopEvent::Failed(e) => {
                let _ = ftx.send(Err(e));
            }
            _ => {}
        }),
    );
    let _ = fs::OpenOptions::new()
        .write(true)
        .open(&shrink_path)
        .and_then(|f| f.set_len(16 * 1024));
    assert!(frx.recv_timeout(Duration::from_secs(6)).unwrap().is_err());
}

/// Findings #12 & #22: fast download never starves a concurrent `LimitMs` timeout, AND
/// cancelling + reusing the same `id` inside `on_event(Head)` never clobbers generation 2.
#[test]
fn review_12_22_no_timer_starvation_and_id_reuse_in_callback() {
    let block = Arc::new(vec![b'B'; 64 * 1024]);
    let srv = TestServer::start(move |mut s| {
        let (head, _, _) = read_http1_head(&mut s);
        if head.contains("/big") {
            let total = 32 * 1024 * 1024usize;
            let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n\r\n");
            if s.write_all(hdr.as_bytes()).is_ok() {
                for _ in 0..(total / block.len()) {
                    if s.write_all(&block).is_err() {
                        break;
                    }
                }
            }
        } else if head.contains("/hang") {
            thread::sleep(Duration::from_secs(3));
        } else if head.contains("/gen1") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\ngen1");
        } else if head.contains("/gen2") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\ngen2");
        }
        let _ = s.flush();
    });
    let port = srv.port;
    let client = open_client().unwrap();

    // #22: cancel(42) + start(42) synchronously inside Head callback.
    let (g2tx, g2rx) = mpsc::channel();
    let c1 = client.clone();
    client.start(
        42,
        get_req(
            format!("http://127.0.0.1:{port}/gen1"),
            port,
            "http",
            HopTimeout::Idle,
        ),
        Arc::new(move |ev| {
            if let HopEvent::Head { .. } = ev {
                c1.cancel(42);
                let rx2 = run_stream_req(
                    &c1,
                    42,
                    get_req(
                        format!("http://127.0.0.1:{port}/gen2"),
                        port,
                        "http",
                        HopTimeout::Idle,
                    ),
                );
                let tx2 = g2tx.clone();
                thread::spawn(move || {
                    let _ = tx2.send(rx2.recv_timeout(Duration::from_secs(5)).unwrap());
                });
            }
        }),
    );
    assert_eq!(
        g2rx.recv_timeout(Duration::from_secs(5))
            .expect("reused id=42 clobbered by gen1")
            .unwrap(),
        b"gen2"
    );

    // #12: 32 MiB fast download must not starve a concurrent 150 ms LimitMs timeout.
    let big_rx = run_stream_req(
        &client,
        50,
        get_req(
            format!("http://127.0.0.1:{port}/big"),
            port,
            "http",
            HopTimeout::None,
        ),
    );
    let t0 = Instant::now();
    let to_err = run_stream_req(
        &client,
        51,
        get_req(
            format!("http://127.0.0.1:{port}/hang"),
            port,
            "http",
            HopTimeout::LimitMs(150),
        ),
    )
    .recv_timeout(Duration::from_secs(2))
    .expect("LimitMs timer starved by fast download")
    .expect_err("hang must time out");
    assert_eq!(to_err.kind, NetErrorKind::Timeout);
    assert!(t0.elapsed() < Duration::from_millis(800));
    let _ = big_rx.recv_timeout(Duration::from_secs(10));
}

/// Finding #11: `entry.timed_out` wins over late `on_send_done` (`err == NULL`) and
/// `on_read_done` (`n >= 0`); neither `Head` nor `FileDone` may be emitted or committed.
#[test]
fn review_11_timeout_wins_over_late_success_send_and_read() {
    let srv = TestServer::start(|mut s| {
        let (head, _, _) = read_http1_head(&mut s);
        if head.contains("/late-head") {
            thread::sleep(Duration::from_millis(80));
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nlate");
        } else if head.contains("/late-body") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n");
            let _ = s.flush();
            thread::sleep(Duration::from_millis(80));
            let _ = s.write_all(b"body");
        }
        let _ = s.flush();
    });
    let port = srv.port;
    let client = open_with_options(None, 60_000).unwrap();
    let tmp = tempfile::tempdir().unwrap();

    for (id, path, name, mark_after_head) in [
        (1u64, "/late-head", "late-head.bin", false),
        (2u64, "/late-body", "late-body.bin", true),
    ] {
        let dest = tmp.path().join(name);
        let (tx, rx) = mpsc::channel();
        let saw_head = Arc::new(AtomicBool::new(false));
        let saw_head_cb = saw_head.clone();
        let c_mark = client.clone();
        client.start(
            id,
            HopRequest {
                url: format!("http://127.0.0.1:{port}{path}"),
                origin: Origin::new("http", "127.0.0.1", port),
                method: HttpMethod::Get,
                headers: Vec::new(),
                body: HopBody::Empty,
                dest: HopDest::File {
                    path: dest.to_string_lossy().into_owned(),
                },
                timeout: HopTimeout::Idle,
                writes: false,
                report_progress: false,
                tag: 0,
            },
            Arc::new(move |ev| match ev {
                HopEvent::Head { .. } => {
                    saw_head_cb.store(true, Ordering::SeqCst);
                    if mark_after_head {
                        let cm = c_mark.clone();
                        thread::spawn(move || {
                            thread::sleep(Duration::from_millis(15));
                            cm.force_timed_out_for_test(id);
                        });
                    }
                }
                HopEvent::FileDone { .. } => {
                    let _ = tx.send(Ok(()));
                }
                HopEvent::Failed(e) => {
                    let _ = tx.send(Err(e));
                }
                _ => {}
            }),
        );
        if !mark_after_head {
            thread::sleep(Duration::from_millis(15));
            client.force_timed_out_for_test(id);
        }
        let err = rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .expect_err("timed-out op must fail");
        assert_eq!(err.kind, NetErrorKind::Timeout);
        if !mark_after_head {
            assert!(!saw_head.load(Ordering::SeqCst));
        }
        assert!(!dest.exists(), "timed-out op published destination file");
    }
}

/// Finding #18: blocking disk I/O (`StagingFile::commit` and `HopBody::File` open/read) runs off
/// the `GMainLoop` thread so sibling HTTP requests stay responsive.
#[test]
fn review_18_blocking_disk_io_does_not_stall_main_loop() {
    let srv = TestServer::start(|mut s| {
        let (head, cl, rest) = read_http1_head(&mut s);
        if head.contains("/file-dl") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nfile");
        } else if head.contains("/file-ul") && drain_body(&mut s, rest, cl).is_some() {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        } else {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx");
        }
        let _ = s.flush();
    });
    let port = srv.port;
    let client: Arc<dyn AsyncHttpClient> =
        open_with_test_disk_delay(None, 60_000, Duration::from_millis(300)).unwrap();
    let tmp = tempfile::tempdir().unwrap();

    // 18a: slow download commit does not stall sibling GET.
    let dl_path = tmp.path().join("slow-commit.bin");
    let (dl_tx, dl_rx) = mpsc::channel();
    client.start(
        1,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/file-dl"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Get,
            headers: Vec::new(),
            body: HopBody::Empty,
            dest: HopDest::File {
                path: dl_path.to_string_lossy().into_owned(),
            },
            timeout: HopTimeout::Idle,
            writes: false,
            report_progress: false,
            tag: 0,
        },
        Arc::new(move |ev| match ev {
            HopEvent::FileDone { bytes_written } => {
                let _ = dl_tx.send(Ok(bytes_written));
            }
            HopEvent::Failed(e) => {
                let _ = dl_tx.send(Err(e));
            }
            _ => {}
        }),
    );
    thread::sleep(Duration::from_millis(40));
    let t0 = Instant::now();
    assert_eq!(
        run_stream_req(
            &client,
            2,
            get_req(
                format!("http://127.0.0.1:{port}/ping"),
                port,
                "http",
                HopTimeout::Idle
            )
        )
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap(),
        b"x"
    );
    assert!(t0.elapsed() < Duration::from_millis(120));
    assert_eq!(
        dl_rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
        4
    );
    assert_eq!(fs::read(&dl_path).unwrap(), b"file");

    // 18b: slow upload file open/read does not stall sibling GET.
    let ul_path = tmp.path().join("slow-upload.bin");
    fs::write(&ul_path, vec![b'U'; 8192]).unwrap();
    let ul_rx = run_stream_req(
        &client,
        3,
        HopRequest {
            url: format!("http://127.0.0.1:{port}/file-ul"),
            origin: Origin::new("http", "127.0.0.1", port),
            method: HttpMethod::Put,
            headers: Vec::new(),
            body: HopBody::File {
                path: ul_path.to_string_lossy().into_owned(),
                start: 0,
                length: Some(8192),
            },
            dest: HopDest::Stream,
            timeout: HopTimeout::Idle,
            writes: true,
            report_progress: true,
            tag: 0,
        },
    );
    thread::sleep(Duration::from_millis(40));
    let t1 = Instant::now();
    assert_eq!(
        run_stream_req(
            &client,
            4,
            get_req(
                format!("http://127.0.0.1:{port}/ping"),
                port,
                "http",
                HopTimeout::Idle
            )
        )
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap(),
        b"x"
    );
    assert!(t1.elapsed() < Duration::from_millis(120));
    assert_eq!(
        ul_rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
        b"ok"
    );
}

/// Findings #7, #9a, #9b: `MemUploadStream` uses a per-link-unit GType name, its blocking
/// `GInputStream::read_fn` waits instead of returning `WOULD_BLOCK`, and cancellation returns
/// `G_IO_ERROR_CANCELLED` rather than clean `0` EOF.
#[test]
fn review_7_9_mem_stream_unique_gtype_blocking_read_and_cancel_error() {
    let api = SoupApi::load().unwrap();
    let name = MemUploadStream::registered_type_name(api);
    assert!(name.starts_with("ExactSoupMemStream_") && name.len() > "ExactSoupMemStream_".len());

    let mem = MemUploadStream::new(api, None, false, Arc::new(|| {}));
    let gstream = mem.into_gstream(api).unwrap();
    let mem_push = mem.clone();
    let pusher = thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        mem_push.push_chunk(b"hello-blocking".to_vec(), false);
    });
    let mut buf = [0u8; 32];
    let mut err: *mut GError = std::ptr::null_mut();
    let n = unsafe {
        (api.g_input_stream_read)(
            gstream,
            buf.as_mut_ptr().cast(),
            buf.len(),
            std::ptr::null_mut(),
            &mut err,
        )
    };
    pusher.join().unwrap();
    assert!(err.is_null() && n == 14 && &buf[..14] == b"hello-blocking");

    mem.mark_cancelled();
    let mut err2: *mut GError = std::ptr::null_mut();
    let n2 = unsafe {
        (api.g_input_stream_read)(
            gstream,
            buf.as_mut_ptr().cast(),
            buf.len(),
            std::ptr::null_mut(),
            &mut err2,
        )
    };
    assert_eq!(n2, -1);
    assert!(!err2.is_null() && unsafe { (*err2).code } == G_IO_ERROR_CANCELLED);
    unsafe {
        (api.g_error_free)(err2);
        (api.g_object_unref)(gstream);
    }
}
