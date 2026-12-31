//! Minimal zero-dependency RFC 7540 HTTP/2 over TLS 1.3 test server, shared HTTP test helpers,
//! and interleaved loopback / TLS 1.3 / HTTP/2 benchmarks vs direct `libsoup-3.0` (B.21).

use super::soup::open_with_options;
use super::soup_ffi::{
    create_nonblocking_pipe, GError, SoupApi, SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
    SOUP_MESSAGE_NO_REDIRECT,
};
use exact_grants::{HttpMethod, Origin};
use exact_service_http::{
    AsyncHttpClient, HopBody, HopDest, HopError, HopEvent, HopRequest, HopTimeout,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::{
    collections::BTreeMap,
    ffi::{c_char, CString},
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    os::fd::IntoRawFd,
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const CA_DER: &[u8] = include_bytes!("../../tests/fixtures/tls/local-ca.der");
const LEAF_DER: &[u8] = include_bytes!("../../tests/fixtures/tls/local-leaf.der");
const LEAF_KEY_DER: &[u8] = include_bytes!("../../tests/fixtures/tls/local-leaf-key.der");

pub(super) fn ca_pem_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tls/local-ca.pem")
}

pub(super) fn tls_server_config(alpn: &[&[u8]]) -> Arc<ServerConfig> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let certs = vec![
        CertificateDer::from(LEAF_DER.to_vec()),
        CertificateDer::from(CA_DER.to_vec()),
    ];
    let key = PrivateKeyDer::try_from(LEAF_KEY_DER.to_vec()).unwrap();
    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap();
    cfg.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    Arc::new(cfg)
}

pub(super) struct TestServer {
    pub(super) port: u16,
    pub(super) accepted: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    pub(super) fn start<F: Fn(TcpStream) + Send + Sync + 'static>(handler: F) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (acc_s, stop_s, handler) = (accepted.clone(), stop.clone(), Arc::new(handler));
        let handle = thread::spawn(move || {
            for incoming in listener.incoming() {
                if stop_s.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(s) = incoming else { continue };
                acc_s.fetch_add(1, Ordering::Relaxed);
                let _ = s.set_nodelay(true);
                let h = handler.clone();
                thread::spawn(move || h(s));
            }
        });
        Self {
            port,
            accepted,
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

pub(super) fn make_req(
    method: HttpMethod,
    scheme: &str,
    port: u16,
    path: &str,
    body: HopBody,
    dest: HopDest,
    timeout: HopTimeout,
) -> HopRequest {
    HopRequest {
        url: format!("{scheme}://127.0.0.1:{port}{path}"),
        origin: Origin::new(scheme, "127.0.0.1", port),
        writes: !matches!(method, HttpMethod::Get | HttpMethod::Head),
        method,
        headers: Vec::new(),
        body,
        dest,
        timeout,
        report_progress: false,
        tag: 0,
    }
}

pub(super) fn run_stream_req(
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

#[derive(Clone, Copy)]
pub(super) enum H2Mode {
    OneByte,
    Multiplexed(usize),
    Large(usize),
}

fn h2_write_frame(
    w: &mut impl Write,
    ftype: u8,
    flags: u8,
    sid: u32,
    payload: &[u8],
) -> std::io::Result<()> {
    let len = payload.len();
    let hdr = [
        ((len >> 16) & 0xff) as u8,
        ((len >> 8) & 0xff) as u8,
        (len & 0xff) as u8,
        ftype,
        flags,
        ((sid >> 24) & 0x7f) as u8,
        ((sid >> 16) & 0xff) as u8,
        ((sid >> 8) & 0xff) as u8,
        (sid & 0xff) as u8,
    ];
    w.write_all(&hdr)?;
    if !payload.is_empty() {
        w.write_all(payload)?;
    }
    Ok(())
}

fn h2_read_frame(r: &mut impl Read) -> std::io::Result<(u8, u8, u32, Vec<u8>)> {
    let mut hdr = [0u8; 9];
    r.read_exact(&mut hdr)?;
    let len = ((hdr[0] as usize) << 16) | ((hdr[1] as usize) << 8) | (hdr[2] as usize);
    let sid = (((hdr[5] & 0x7f) as u32) << 24)
        | ((hdr[6] as u32) << 16)
        | ((hdr[7] as u32) << 8)
        | (hdr[8] as u32);
    let mut payload = vec![0u8; len];
    if len > 0 {
        r.read_exact(&mut payload)?;
    }
    Ok((hdr[3], hdr[4], sid, payload))
}

pub(super) fn start_h2_server(mode: H2Mode) -> TestServer {
    let cfg = tls_server_config(&[b"h2"]);
    TestServer::start(move |tcp| {
        if let Ok(conn) = ServerConnection::new(cfg.clone()) {
            serve_h2_conn(StreamOwned::new(conn, tcp), mode);
        }
    })
}

fn serve_h2_conn(mut s: StreamOwned<ServerConnection, TcpStream>, mode: H2Mode) {
    let mut preface = [0u8; 24];
    if s.read_exact(&mut preface).is_err() || &preface != b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n" {
        return;
    }
    if h2_write_frame(&mut s, 0x04, 0, 0, &[0, 3, 0, 0, 0, 128]).is_err() || s.flush().is_err() {
        return;
    }
    let (mut pending_multi, mut conn_win, mut init_win) = (Vec::new(), 65_535i64, 65_535i64);
    let (mut stream_wins, mut large_rem) =
        (BTreeMap::<u32, i64>::new(), BTreeMap::<u32, usize>::new());
    let block = vec![b'H'; 16_384];

    loop {
        if !large_rem.is_empty() {
            let mut progressed = false;
            for sid in large_rem.keys().copied().collect::<Vec<_>>() {
                while conn_win > 0 {
                    let sw = *stream_wins.get(&sid).unwrap_or(&init_win);
                    let rem = *large_rem.get(&sid).unwrap_or(&0);
                    if sw <= 0 || rem == 0 {
                        break;
                    }
                    let take = rem.min(16_384).min(conn_win as usize).min(sw as usize);
                    let done = take == rem;
                    if h2_write_frame(&mut s, 0x00, u8::from(done), sid, &block[..take]).is_err() {
                        return;
                    }
                    conn_win -= take as i64;
                    stream_wins.insert(sid, sw - take as i64);
                    if done {
                        large_rem.remove(&sid);
                    } else {
                        large_rem.insert(sid, rem - take);
                    }
                    progressed = true;
                }
            }
            if progressed && s.flush().is_err() {
                return;
            }
        }
        let Ok((ftype, flags, sid, payload)) = h2_read_frame(&mut s) else {
            break;
        };
        match ftype {
            0x04 if flags & 0x01 == 0 => {
                for c in payload.chunks_exact(6) {
                    if u16::from_be_bytes([c[0], c[1]]) == 4 {
                        let val = i64::from(u32::from_be_bytes([c[2], c[3], c[4], c[5]]));
                        let delta = val - init_win;
                        init_win = val;
                        for w in stream_wins.values_mut() {
                            *w += delta;
                        }
                    }
                }
                if h2_write_frame(&mut s, 0x04, 0x01, 0, &[]).is_err() || s.flush().is_err() {
                    return;
                }
            }
            0x06 if flags & 0x01 == 0 => {
                if h2_write_frame(&mut s, 0x06, 0x01, 0, &payload).is_err() || s.flush().is_err() {
                    return;
                }
            }
            0x08 if payload.len() == 4 => {
                let inc =
                    i64::from(u32::from_be_bytes(payload[..4].try_into().unwrap()) & 0x7fff_ffff);
                if sid == 0 {
                    conn_win += inc;
                } else {
                    *stream_wins.entry(sid).or_insert(init_win) += inc;
                }
            }
            0x01 => match mode {
                H2Mode::OneByte => {
                    if h2_write_frame(&mut s, 0x01, 0x04, sid, &[0x88]).is_err()
                        || h2_write_frame(&mut s, 0x00, 0x01, sid, b"x").is_err()
                        || s.flush().is_err()
                    {
                        return;
                    }
                }
                H2Mode::Multiplexed(target) => {
                    pending_multi.push(sid);
                    if pending_multi.len() == target {
                        for &st in &pending_multi {
                            if h2_write_frame(&mut s, 0x01, 0x04, st, &[0x88]).is_err() {
                                return;
                            }
                        }
                        let _ = s.flush();
                        for round in 0..4u8 {
                            for &st in &pending_multi {
                                let chunk = format!("s{st}-r{round};");
                                if h2_write_frame(
                                    &mut s,
                                    0x00,
                                    u8::from(round == 3),
                                    st,
                                    chunk.as_bytes(),
                                )
                                .is_err()
                                {
                                    return;
                                }
                            }
                            let _ = s.flush();
                        }
                        pending_multi.clear();
                    }
                }
                H2Mode::Large(total) => {
                    if h2_write_frame(&mut s, 0x01, 0x04, sid, &[0x88]).is_err() {
                        return;
                    }
                    stream_wins.entry(sid).or_insert(init_win);
                    large_rem.insert(sid, total);
                }
            },
            0x07 => break,
            _ => {}
        }
    }
}

fn serve_h1_stream<S: Read + Write>(stream: S, big_len: usize, blk: &[u8]) {
    let mut reader = BufReader::with_capacity(64 * 1024, stream);
    let mut scratch = vec![0u8; 256 * 1024];
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let mut cl = 0usize;
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 {
                return;
            }
            let t = h.trim_end_matches(['\r', '\n']);
            if t.is_empty() {
                break;
            }
            if let Some((k, v)) = t.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    cl = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut left = cl;
        while left > 0 {
            let want = left.min(scratch.len());
            if reader.read_exact(&mut scratch[..want]).is_err() {
                return;
            }
            left -= want;
        }
        let w = reader.get_mut();
        let res = if line.contains("/1b") {
            w.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx")
        } else if line.contains("/upload") {
            let body = format!("{cl}");
            w.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
        } else {
            let mut ok = w.write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Length: {big_len}\r\n\r\n").as_bytes(),
            );
            for _ in 0..(big_len / blk.len()) {
                if ok.is_err() {
                    break;
                }
                ok = w.write_all(blk);
            }
            ok
        };
        if res.is_err() || w.flush().is_err() {
            break;
        }
    }
}

#[test]
#[ignore = "interleaved loopback/TLS/HTTP2 benchmark vs direct libsoup; run --release -- --ignored --nocapture"]
fn bench_linux_soup_vs_direct_loopback_tls_h2() {
    let big_len = 64 * 1024 * 1024usize;
    let blk = Arc::new(vec![b'L'; 256 * 1024]);
    let b1 = blk.clone();
    let h1_srv = TestServer::start(move |s| serve_h1_stream(s, big_len, &b1));
    let tls_cfg = tls_server_config(&[b"http/1.1"]);
    let b2 = blk.clone();
    let tls_srv = TestServer::start(move |tcp| {
        if let Ok(conn) = ServerConnection::new(tls_cfg.clone()) {
            serve_h1_stream(StreamOwned::new(conn, tcp), big_len, &b2);
        }
    });
    let h2_1b = start_h2_server(H2Mode::OneByte);
    let h2_64m = start_h2_server(H2Mode::Large(big_len));

    let api = SoupApi::load().unwrap();
    let ca = ca_pem_path();
    let ca_c = CString::new(ca.as_os_str().as_encoded_bytes()).unwrap();
    let direct_ctx = unsafe { (api.g_main_context_new)() };
    unsafe { (api.g_main_context_push_thread_default)(direct_ctx) };
    let direct_sess = unsafe {
        let s = (api.soup_session_new_with_options)(
            c"max-conns".as_ptr(),
            256u32,
            c"max-conns-per-host".as_ptr(),
            256u32,
            c"timeout".as_ptr(),
            0u32,
            c"idle-timeout".as_ptr(),
            60u32,
            ptr::null::<c_char>(),
        );
        (api.soup_session_remove_feature_by_type)(s, (api.soup_auth_manager_get_type)());
        let mut err: *mut GError = ptr::null_mut();
        let db = (api.g_tls_file_database_new)(ca_c.as_ptr(), &mut err);
        (api.soup_session_set_tls_database)(s, db);
        (api.g_object_unref)(db);
        s
    };
    let exact_client: Arc<dyn AsyncHttpClient> = open_with_options(Some(&ca), 60_000).unwrap();

    let direct_get = |url: &str, expect_len: usize| -> f64 {
        let url_c = CString::new(url).unwrap();
        let mut buf = vec![0u8; 256 * 1024];
        let t0 = Instant::now();
        unsafe {
            let msg = (api.soup_message_new)(c"GET".as_ptr(), url_c.as_ptr());
            (api.soup_message_add_flags)(
                msg,
                SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
            );
            let mut err: *mut GError = ptr::null_mut();
            let st = (api.soup_session_send)(direct_sess, msg, ptr::null_mut(), &mut err);
            assert!(err.is_null() && !st.is_null());
            let mut total = 0usize;
            loop {
                let n = (api.g_input_stream_read)(
                    st,
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    ptr::null_mut(),
                    &mut err,
                );
                assert!(err.is_null() && n >= 0);
                if n == 0 {
                    break;
                }
                total += n as usize;
            }
            assert_eq!(total, expect_len);
            (api.g_object_unref)(st);
            (api.g_object_unref)(msg);
        }
        t0.elapsed().as_secs_f64() * 1e6
    };

    let next_id = AtomicUsize::new(1);
    let exact_get = |scheme: &str, port: u16, path: &str, expect_len: usize| -> f64 {
        let id = next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let (tx, rx) = mpsc::channel();
        let got = Arc::new(AtomicUsize::new(0));
        let (got_cb, c) = (got.clone(), exact_client.clone());
        let t0 = Instant::now();
        exact_client.start(
            id,
            make_req(
                HttpMethod::Get,
                scheme,
                port,
                path,
                HopBody::Empty,
                HopDest::Stream,
                HopTimeout::Idle,
            ),
            Arc::new(move |ev| match ev {
                HopEvent::Chunk { bytes, done } => {
                    got_cb.fetch_add(bytes.len(), Ordering::Relaxed);
                    if done {
                        let _ = tx.send(Ok(()));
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
        rx.recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
        assert_eq!(got.load(Ordering::Relaxed), expect_len);
        t0.elapsed().as_secs_f64() * 1e6
    };

    let ul_chunk = vec![b'U'; 256 * 1024];
    let direct_ul_64m = || -> f64 {
        let url_c = CString::new(format!("https://127.0.0.1:{}/upload", tls_srv.port)).unwrap();
        let t0 = Instant::now();
        let (reader, writer) = create_nonblocking_pipe(1024 * 1024).unwrap();
        let gstream = unsafe { (api.g_unix_input_stream_new)(reader.into_raw_fd(), 1) };
        let msg = unsafe { (api.soup_message_new)(c"PUT".as_ptr(), url_c.as_ptr()) };
        unsafe {
            (api.soup_message_add_flags)(
                msg,
                SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
            );
            (api.soup_message_set_request_body)(msg, ptr::null(), gstream, big_len as isize);
            (api.g_object_unref)(gstream);
        }
        let chunk = ul_chunk.clone();
        let feeder = thread::spawn(move || {
            let mut file = std::fs::File::from(writer);
            for _ in 0..(big_len / chunk.len()) {
                let mut off = 0;
                while off < chunk.len() {
                    match file.write(&chunk[off..]) {
                        Ok(n) => off += n,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::yield_now(),
                        Err(_) => return,
                    }
                }
            }
        });
        unsafe {
            let mut err: *mut GError = ptr::null_mut();
            let st = (api.soup_session_send)(direct_sess, msg, ptr::null_mut(), &mut err);
            feeder.join().unwrap();
            assert!(err.is_null() && !st.is_null());
            let mut reply = [0u8; 64];
            let n = (api.g_input_stream_read)(
                st,
                reply.as_mut_ptr().cast(),
                reply.len(),
                ptr::null_mut(),
                &mut err,
            );
            assert!(
                err.is_null() && n > 0 && &reply[..n as usize] == format!("{big_len}").as_bytes()
            );
            (api.g_object_unref)(st);
            (api.g_object_unref)(msg);
        }
        t0.elapsed().as_secs_f64() * 1e6
    };

    let exact_ul_64m = || -> f64 {
        let id = next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let (tx, rx) = mpsc::channel();
        let (sent, c) = (Arc::new(AtomicUsize::new(0)), exact_client.clone());
        let t0 = Instant::now();
        exact_client.start(
            id,
            make_req(
                HttpMethod::Put,
                "https",
                tls_srv.port,
                "/upload",
                HopBody::Stream {
                    length: Some(big_len as u64),
                },
                HopDest::Stream,
                HopTimeout::Idle,
            ),
            Arc::new(move |ev| match ev {
                HopEvent::BodyWant { max_bytes } => {
                    let prev = sent.load(Ordering::Relaxed);
                    if prev < big_len {
                        let take = max_bytes.min(big_len - prev);
                        sent.store(prev + take, Ordering::Relaxed);
                        c.push_body(id, vec![b'U'; take], prev + take == big_len);
                    }
                }
                HopEvent::Chunk { done: true, .. } => {
                    let _ = tx.send(Ok(()));
                }
                HopEvent::Chunk { done: false, .. } => c.read_next(id),
                HopEvent::Failed(e) => {
                    let _ = tx.send(Err(e));
                }
                _ => {}
            }),
        );
        rx.recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
        t0.elapsed().as_secs_f64() * 1e6
    };

    let run_pair = |label: &str,
                    rounds: usize,
                    acc: &AtomicUsize,
                    d_fn: &dyn Fn() -> f64,
                    e_fn: &dyn Fn() -> f64| {
        let _ = (d_fn(), e_fn());
        let acc_before = acc.load(Ordering::Relaxed);
        let (mut ds, mut es) = (Vec::with_capacity(rounds), Vec::with_capacity(rounds));
        for i in 0..rounds {
            if i % 2 == 0 {
                ds.push(d_fn());
                es.push(e_fn());
            } else {
                es.push(e_fn());
                ds.push(d_fn());
            }
        }
        ds.sort_by(f64::total_cmp);
        es.sort_by(f64::total_cmp);
        let (dm, em) = (ds[ds.len() / 2], es[es.len() / 2]);
        println!(
            "[SOUP_INTERLEAVED] {label} direct={dm:.1}us exact={em:.1}us ratio={:.2}% delta={:+.1}us new_conns={}",
            (em / dm) * 100.0, em - dm, acc.load(Ordering::Relaxed) - acc_before
        );
    };

    for (label, scheme, port, path, len, rounds, acc) in [
        (
            "loopback_h1_1b",
            "http",
            h1_srv.port,
            "/1b",
            1usize,
            30usize,
            &h1_srv.accepted,
        ),
        (
            "loopback_h1_64m",
            "http",
            h1_srv.port,
            "/64m",
            big_len,
            5usize,
            &h1_srv.accepted,
        ),
        (
            "tls_h1_1b",
            "https",
            tls_srv.port,
            "/1b",
            1usize,
            30usize,
            &tls_srv.accepted,
        ),
        (
            "tls_h1_64m",
            "https",
            tls_srv.port,
            "/64m",
            big_len,
            5usize,
            &tls_srv.accepted,
        ),
        (
            "tls_h2_1b",
            "https",
            h2_1b.port,
            "/1b",
            1usize,
            30usize,
            &h2_1b.accepted,
        ),
        (
            "tls_h2_64m",
            "https",
            h2_64m.port,
            "/64m",
            big_len,
            5usize,
            &h2_64m.accepted,
        ),
    ] {
        let url = format!("{scheme}://127.0.0.1:{port}{path}");
        run_pair(label, rounds, acc, &|| direct_get(&url, len), &|| {
            exact_get(scheme, port, path, len)
        });
    }
    run_pair(
        "tls_h1_ul_64m",
        5,
        &tls_srv.accepted,
        &direct_ul_64m,
        &exact_ul_64m,
    );

    unsafe {
        (api.g_object_unref)(direct_sess);
        (api.g_main_context_pop_thread_default)(direct_ctx);
        (api.g_main_context_unref)(direct_ctx);
    }
    drop(exact_client);
}
