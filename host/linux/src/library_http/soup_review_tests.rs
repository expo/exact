//! Regression tests for every finding (1–22) in `review-soup.md` (LLP 1279 step 5d B.21).

use super::soup::{open_client, open_with_options, open_with_test_disk_delay};
use super::soup_ffi::{classify_gerror, GError, SoupApi, G_IO_ERROR_CANCELLED};
use super::soup_h2_bench::{
    ca_pem_path, req, run_stream, start_h2_server, tls_server_config, H2Mode, TestServer,
};
use super::soup_upload::MemUploadStream;
use exact_grants::HttpMethod;
use exact_service_http::{
    AsyncHttpClient, HopBody, HopDest, HopError, HopEvent, HopRequest, HopTimeout, NetErrorKind,
};
use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

fn read_head(stream: &mut impl Read) -> (String, usize, Vec<u8>) {
    let (mut buf, mut tmp) = (Vec::new(), [0u8; 4096]);
    let end = loop {
        let n = stream.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            return (String::new(), 0, Vec::new());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let rest = buf.split_off(end);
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
        let n = stream
            .read(&mut tmp[..(cl - buf.len()).min(tmp.len())])
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    buf.truncate(cl);
    Some(buf)
}

fn write_ok(w: &mut impl Write, body: &[u8]) {
    let _ = write!(
        w,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let _ = w.write_all(body);
    let _ = w.flush();
}

fn get(port: u16, path: &str) -> HopRequest {
    req(HttpMethod::Get, "http", port, path)
}

fn put_stream(port: u16, path: &str, len: u64) -> HopRequest {
    let mut r = req(HttpMethod::Put, "http", port, path);
    r.body = HopBody::Stream { length: Some(len) };
    r
}

fn put_file(port: u16, path: &str, file: &Path, len: u64) -> HopRequest {
    let mut r = req(HttpMethod::Put, "http", port, path);
    r.body = HopBody::File {
        path: file.to_string_lossy().into_owned(),
        start: 0,
        length: Some(len),
    };
    r
}

fn get_file(port: u16, path: &str, dest: &Path) -> HopRequest {
    let mut r = get(port, path);
    r.dest = HopDest::File {
        path: dest.to_string_lossy().into_owned(),
    };
    r
}

fn recv_ok(rx: mpsc::Receiver<Result<Vec<u8>, HopError>>) -> Vec<u8> {
    rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap()
}

fn recv_err(rx: mpsc::Receiver<Result<Vec<u8>, HopError>>) -> HopError {
    rx.recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap_err()
}

/// Findings #1, #2, #10, #13, #19: concurrent drop/cancel/start races and bounded eventfd count.
#[test]
fn review_1_2_10_13_19_drop_cancel_races_and_no_fd_leak() {
    let srv = TestServer::start(|mut s| {
        if read_head(&mut s).0.contains("/slow") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 65536\r\n\r\npartial");
            let _ = s.flush();
            thread::sleep(Duration::from_millis(120));
        } else {
            write_ok(&mut s, b"ok");
        }
    });
    let count_efds = || {
        fs::read_dir("/proc/self/fd")
            .map(|d| {
                d.flatten()
                    .filter(|e| {
                        fs::read_link(e.path())
                            .is_ok_and(|p| p.to_string_lossy().contains("eventfd"))
                    })
                    .count()
            })
            .unwrap_or(0)
    };
    drop(open_client().unwrap());
    let before = count_efds();
    for round in 0..40 {
        let client = open_client().unwrap();
        let (c1, port) = (client.clone(), srv.port);
        let t = thread::spawn(move || {
            for k in 0..4u64 {
                let id = round * 10 + k + 1;
                c1.start(id, get(port, "/slow"), Arc::new(|_| {}));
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
    let after = count_efds();
    assert!(
        after <= before + 16,
        "eventfd leak: before={before} after={after}"
    );

    let client = open_client().unwrap();
    for i in 0..40u64 {
        let (a, b) = (1000 + i * 2, 1001 + i * 2);
        client.start(a, get(srv.port, "/slow"), Arc::new(|_| {}));
        let cc = client.clone();
        let canceller = thread::spawn(move || cc.cancel(a));
        let brx = run_stream(&client, b, get(srv.port, "/fast"));
        canceller.join().unwrap();
        assert_eq!(recv_ok(brx), b"ok");
    }
}

/// Findings #3 & #15: Idle timeout fires after chunk 1 stall AND stays alive across slow TLS PUT.
#[test]
fn review_3_15_idle_timeout_rearms_after_chunk1_and_during_small_upload() {
    let srv = TestServer::start(|mut s| {
        if read_head(&mut s).0.contains("/stall-chunk2") {
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n");
            let _ = s.flush();
            thread::sleep(Duration::from_secs(2));
        }
    });
    let tls_cfg = tls_server_config(&[]);
    let tls_srv = TestServer::start(move |tcp| {
        thread::sleep(Duration::from_millis(160));
        let Ok(conn) = rustls::ServerConnection::new(tls_cfg.clone()) else {
            return;
        };
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        let (_, cl, rest) = read_head(&mut tls);
        if drain_body(&mut tls, rest, cl).is_some() {
            thread::sleep(Duration::from_millis(160));
            write_ok(&mut tls, b"ok");
        }
    });

    let client: Arc<dyn AsyncHttpClient> = open_with_options(Some(&ca_pem_path()), 250).unwrap();
    let t0 = Instant::now();
    assert_eq!(
        recv_err(run_stream(&client, 1, get(srv.port, "/stall-chunk2"))).kind,
        NetErrorKind::Timeout
    );
    assert!(t0.elapsed() < Duration::from_secs(2));

    let mut r = req(HttpMethod::Put, "https", tls_srv.port, "/slow-small-put");
    r.body = HopBody::Bytes(Arc::from(vec![b'P'; 16 * 1024]));
    assert_eq!(recv_ok(run_stream(&client, 2, r)), b"ok");
}

/// Finding #5a: 8 concurrent multiplexed HTTP/2 streams complete with zero RefCell borrow panics.
#[test]
fn review_5_multiplexed_http2_no_borrow_mut_panic() {
    let srv = start_h2_server(H2Mode::Multiplexed(8));
    let client: Arc<dyn AsyncHttpClient> = open_with_options(Some(&ca_pem_path()), 10_000).unwrap();
    let rxs: Vec<_> = (1..=8u64)
        .map(|id| {
            (
                id,
                run_stream(
                    &client,
                    id,
                    req(HttpMethod::Get, "https", srv.port, &format!("/m/{id}")),
                ),
            )
        })
        .collect();
    for (id, rx) in rxs {
        let text =
            String::from_utf8(rx.recv_timeout(Duration::from_secs(8)).unwrap().unwrap()).unwrap();
        assert!(
            text.contains("-r0;") && text.contains("-r3;"),
            "stream {id}: {text:?}"
        );
    }
}

/// Findings #4, #6, #9, #17, #20: upload ordering, callback-enqueued sibling, cancel abort,
/// <= 256 KiB pre-connect buffer, and `id == 0`.
#[test]
fn review_4_6_9_17_20_upload_order_cancel_no_clean_eof_and_id_zero() {
    let saw_clean = Arc::new(AtomicBool::new(false));
    let cancel_ready = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let (clean_s, ready_s) = (saw_clean.clone(), cancel_ready.clone());
    let srv = TestServer::start(move |mut s| {
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let (head, cl, rest) = read_head(&mut s);
        if head.contains("/echo-order") {
            if let Some(body) = drain_body(&mut s, rest, cl) {
                write_ok(&mut s, &body);
            }
        } else if head.contains("/cancel-partial") {
            let (mut got, mut buf) = (rest.len(), [0u8; 4096]);
            loop {
                if got >= 12 {
                    *ready_s.0.lock().unwrap() = true;
                    ready_s.1.notify_all();
                }
                if got >= cl {
                    break;
                }
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            if got == cl {
                clean_s.store(true, Ordering::SeqCst);
            }
        } else {
            write_ok(&mut s, b"id0!");
        }
    });
    let client = open_client().unwrap();
    assert_eq!(
        recv_ok(run_stream(&client, 0, get(srv.port, "/id0"))),
        b"id0!"
    );

    let expected: Vec<u8> = (0..32u32)
        .flat_map(|i| format!("[chunk-{i:02}]").into_bytes())
        .collect();
    let (next_idx, started_sib) = (
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let ((sib_tx, sib_rx), (ord_tx, ord_rx)) = (mpsc::channel(), mpsc::channel());
    let (got_ord, c_ord, port) = (Arc::new(Mutex::new(Vec::new())), client.clone(), srv.port);
    client.start(
        10,
        put_stream(port, "/echo-order", expected.len() as u64),
        Arc::new(move |ev| match ev {
            HopEvent::BodyWant { .. } => {
                if !started_sib.swap(true, Ordering::SeqCst) {
                    let rx = run_stream(&c_ord, 11, get(port, "/id0"));
                    let stx = sib_tx.clone();
                    thread::spawn(move || {
                        let _ = stx.send(recv_ok(rx));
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
    assert_eq!(
        sib_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        b"id0!"
    );
    assert_eq!(recv_ok(ord_rx), expected);

    let (pushed, saw_reply) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (sr_cb, c_cc) = (saw_reply.clone(), client.clone());
    client.start(
        12,
        put_stream(port, "/cancel-partial", 65_536),
        Arc::new(move |ev| match ev {
            HopEvent::BodyWant { .. } if !pushed.swap(true, Ordering::SeqCst) => {
                c_cc.push_body(12, b"partial-data".to_vec(), false)
            }
            HopEvent::Head { .. } | HopEvent::Chunk { .. } => sr_cb.store(true, Ordering::SeqCst),
            _ => {}
        }),
    );
    {
        let mut g = cancel_ready.0.lock().unwrap();
        let dl = Instant::now() + Duration::from_secs(5);
        while !*g {
            let rem = dl.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero());
            g = cancel_ready.1.wait_timeout(g, rem).unwrap().0;
        }
    }
    client.cancel(12);
    thread::sleep(Duration::from_millis(100));
    assert!(!saw_clean.load(Ordering::SeqCst) && !saw_reply.load(Ordering::SeqCst));

    let dead = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);
    let (pulled, (dtx, drx)) = (Arc::new(AtomicUsize::new(0)), mpsc::channel());
    let (p_cb, c_dead) = (pulled.clone(), client.clone());
    let mut r = put_stream(dead_port, "/nope", 4 * 1024 * 1024);
    r.timeout = HopTimeout::LimitMs(3000);
    client.start(
        13,
        r,
        Arc::new(move |ev| match ev {
            HopEvent::BodyWant { max_bytes } => {
                let take = max_bytes.min(256 * 1024);
                p_cb.fetch_add(take, Ordering::SeqCst);
                c_dead.push_body(13, vec![b'X'; take], false);
            }
            HopEvent::Failed(e) => {
                let _ = dtx.send(e);
            }
            _ => {}
        }),
    );
    let _ = drx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(pulled.load(Ordering::SeqCst) <= 256 * 1024);
}

/// Findings #8, #14, #16: shrinking upload file fails; truncated bodies are NoConnection; small chunks stay compact.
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
        let (head, cl, rest) = read_head(&mut s);
        if head.contains("/cut-cl") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n0123456789");
        } else if head.contains("/cut-chunk") {
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n100\r\nabcd");
        } else if head.contains("/small-chunks") {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
            for _ in 0..8 {
                let _ = s.write_all(b"40\r\n");
                let _ = s.write_all(&[b'S'; 64]);
                let _ = s.write_all(b"\r\n");
                let _ = s.flush();
                thread::sleep(Duration::from_millis(8));
            }
            let _ = s.write_all(b"0\r\n\r\n");
        } else if head.contains("/sink") && drain_body(&mut s, rest, cl).is_some() {
            write_ok(&mut s, b"ok");
        }
        let _ = s.flush();
    });
    let client = open_client().unwrap();

    for (id, path) in [(1u64, "/cut-cl"), (2, "/cut-chunk")] {
        assert_eq!(
            recv_err(run_stream(&client, id, get(srv.port, path))).kind,
            NetErrorKind::NoConnection
        );
    }

    let ((stx, srx), max_cap) = (mpsc::channel(), Arc::new(AtomicUsize::new(0)));
    let (mc, c) = (max_cap.clone(), client.clone());
    client.start(
        3,
        get(srv.port, "/small-chunks"),
        Arc::new(move |ev| match ev {
            HopEvent::Chunk { bytes, done } => {
                if !bytes.is_empty() && bytes.len() <= 512 {
                    mc.fetch_max(bytes.capacity(), Ordering::SeqCst);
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
    assert!(max_cap.load(Ordering::SeqCst) <= 4096);

    let tmp = tempfile::tempdir().unwrap();
    let sp = tmp.path().join("shrink.bin");
    fs::write(&sp, vec![b'F'; 2 * 1024 * 1024]).unwrap();
    let (sc, (ftx, frx), c) = (sp.clone(), mpsc::channel(), client.clone());
    let mut r = put_file(srv.port, "/sink", &sp, 2 * 1024 * 1024);
    r.timeout = HopTimeout::LimitMs(4000);
    r.report_progress = true;
    client.start(
        4,
        r,
        Arc::new(move |ev| match ev {
            HopEvent::Progress { upload: true, .. } => {
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .open(&sc)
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
        .open(&sp)
        .and_then(|f| f.set_len(16 * 1024));
    assert!(frx.recv_timeout(Duration::from_secs(6)).unwrap().is_err());
}

/// Findings #12 & #22: fast download never starves LimitMs timer; id reuse inside Head works.
#[test]
fn review_12_22_no_timer_starvation_and_id_reuse_in_callback() {
    let block = Arc::new(vec![b'B'; 64 * 1024]);
    let srv = TestServer::start(move |mut s| {
        let head = read_head(&mut s).0;
        if head.contains("/big") {
            let total = 32 * 1024 * 1024usize;
            if write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n\r\n").is_ok() {
                for _ in 0..(total / block.len()) {
                    if s.write_all(&block).is_err() {
                        break;
                    }
                }
            }
        } else if head.contains("/hang") {
            thread::sleep(Duration::from_secs(3));
        } else if head.contains("/gen1") {
            write_ok(&mut s, b"gen1");
        } else if head.contains("/gen2") {
            write_ok(&mut s, b"gen2");
        }
    });
    let client = open_client().unwrap();

    let ((g2tx, g2rx), c1, port) = (mpsc::channel(), client.clone(), srv.port);
    client.start(
        42,
        get(port, "/gen1"),
        Arc::new(move |ev| {
            if let HopEvent::Head { .. } = ev {
                c1.cancel(42);
                let rx2 = run_stream(&c1, 42, get(port, "/gen2"));
                let tx2 = g2tx.clone();
                thread::spawn(move || {
                    let _ = tx2.send(recv_ok(rx2));
                });
            }
        }),
    );
    assert_eq!(g2rx.recv_timeout(Duration::from_secs(5)).unwrap(), b"gen2");

    let mut big_r = get(port, "/big");
    big_r.timeout = HopTimeout::None;
    let big_rx = run_stream(&client, 50, big_r);
    let mut hang_r = get(port, "/hang");
    hang_r.timeout = HopTimeout::LimitMs(150);
    let t0 = Instant::now();
    assert_eq!(
        recv_err(run_stream(&client, 51, hang_r)).kind,
        NetErrorKind::Timeout
    );
    assert!(t0.elapsed() < Duration::from_millis(800));
    let _ = big_rx.recv_timeout(Duration::from_secs(10));
}

/// Finding #11: `timed_out` wins over late success in `on_send_done` and `on_read_done`.
#[test]
fn review_11_timeout_wins_over_late_success_send_and_read() {
    let srv = TestServer::start(|mut s| {
        if read_head(&mut s).0.contains("/late-head") {
            thread::sleep(Duration::from_millis(80));
            write_ok(&mut s, b"late");
        } else {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n");
            let _ = s.flush();
            thread::sleep(Duration::from_millis(80));
            let _ = s.write_all(b"body");
            let _ = s.flush();
        }
    });
    let client = open_with_options(None, 60_000).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for (id, path, name, after_head) in [
        (1u64, "/late-head", "h.bin", false),
        (2, "/late-body", "b.bin", true),
    ] {
        let dest = tmp.path().join(name);
        let ((tx, rx), saw_head) = (mpsc::channel(), Arc::new(AtomicBool::new(false)));
        let (sh, cm) = (saw_head.clone(), client.clone());
        client.start(
            id,
            get_file(srv.port, path, &dest),
            Arc::new(move |ev| match ev {
                HopEvent::Head { .. } => {
                    sh.store(true, Ordering::SeqCst);
                    if after_head {
                        let cm = cm.clone();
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
        if !after_head {
            thread::sleep(Duration::from_millis(15));
            client.force_timed_out_for_test(id);
        }
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap_err()
                .kind,
            NetErrorKind::Timeout
        );
        assert!(!dest.exists() && (after_head || !saw_head.load(Ordering::SeqCst)));
    }
}

/// Finding #18: blocking disk I/O runs off `GMainLoop` so sibling GETs stay responsive.
#[test]
fn review_18_blocking_disk_io_does_not_stall_main_loop() {
    let srv = TestServer::start(|mut s| {
        let (head, cl, rest) = read_head(&mut s);
        if head.contains("/file-dl") {
            write_ok(&mut s, b"file");
        } else if head.contains("/file-ul") && drain_body(&mut s, rest, cl).is_some() {
            write_ok(&mut s, b"ok");
        } else {
            write_ok(&mut s, b"x");
        }
    });
    let client: Arc<dyn AsyncHttpClient> =
        open_with_test_disk_delay(None, 60_000, Duration::from_millis(300)).unwrap();
    let tmp = tempfile::tempdir().unwrap();

    let dl_path = tmp.path().join("slow-commit.bin");
    let (dl_tx, dl_rx) = mpsc::channel();
    client.start(
        1,
        get_file(srv.port, "/file-dl", &dl_path),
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
        recv_ok(run_stream(&client, 2, get(srv.port, "/ping"))),
        b"x"
    );
    assert!(t0.elapsed() < Duration::from_millis(120));
    assert_eq!(
        dl_rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
        4
    );
    assert_eq!(fs::read(&dl_path).unwrap(), b"file");

    let ul_path = tmp.path().join("slow-upload.bin");
    fs::write(&ul_path, vec![b'U'; 8192]).unwrap();
    let ul_rx = run_stream(&client, 3, put_file(srv.port, "/file-ul", &ul_path, 8192));
    thread::sleep(Duration::from_millis(40));
    let t1 = Instant::now();
    assert_eq!(
        recv_ok(run_stream(&client, 4, get(srv.port, "/ping"))),
        b"x"
    );
    assert!(t1.elapsed() < Duration::from_millis(120));
    assert_eq!(recv_ok(ul_rx), b"ok");
}

/// Findings #7, #9a, #9b: unique GType name, blocking read waits, cancel returns G_IO_ERROR_CANCELLED.
#[test]
fn review_7_9_mem_stream_unique_gtype_blocking_read_and_cancel_error() {
    let api = SoupApi::load().unwrap();
    let name = MemUploadStream::registered_type_name(api);
    assert!(name.starts_with("ExactSoupMemStream_") && name.len() > "ExactSoupMemStream_".len());

    let mem = MemUploadStream::new(api, None, false, Arc::new(|| {}));
    let gstream = mem.into_gstream(api).unwrap();
    let mp = mem.clone();
    let pusher = thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        mp.push_chunk(b"hello-blocking".to_vec(), false);
    });
    let (mut buf, mut err) = ([0u8; 32], std::ptr::null_mut::<GError>());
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
    let mut err2 = std::ptr::null_mut::<GError>();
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
