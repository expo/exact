//! Minimal zero-dependency RFC 7540 HTTP/2 over TLS 1.3 test server, shared HTTP test helpers,
//! and interleaved loopback / TLS 1.3 / HTTP/2 benchmarks vs direct `libsoup-3.0` (B.21).

use super::soup::open_with_options;
use super::soup_ffi::{
    create_nonblocking_pipe, SoupApi, SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE, SOUP_MESSAGE_NO_REDIRECT,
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
    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            certs,
            PrivateKeyDer::try_from(LEAF_KEY_DER.to_vec()).unwrap(),
        )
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
        let (accepted, stop) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (acc_s, stop_s, h) = (accepted.clone(), stop.clone(), Arc::new(handler));
        let handle = thread::spawn(move || {
            for inc in listener.incoming() {
                if stop_s.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(s) = inc {
                    acc_s.fetch_add(1, Ordering::Relaxed);
                    let _ = s.set_nodelay(true);
                    let h = h.clone();
                    thread::spawn(move || h(s));
                }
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

pub(super) fn req(method: HttpMethod, scheme: &str, port: u16, path: &str) -> HopRequest {
    HopRequest {
        url: format!("{scheme}://127.0.0.1:{port}{path}"),
        origin: Origin::new(scheme, "127.0.0.1", port),
        writes: !matches!(method, HttpMethod::Get | HttpMethod::Head),
        method,
        headers: Vec::new(),
        body: HopBody::Empty,
        dest: HopDest::Stream,
        timeout: HopTimeout::Idle,
        report_progress: false,
        tag: 0,
    }
}

/// Runs `r` on `client`, forwarding every event to `on_ev` and automatically collecting chunks/completion.
pub(super) fn run_with_hook(
    client: &Arc<dyn AsyncHttpClient>,
    id: u64,
    r: HopRequest,
    on_ev: impl Fn(&HopEvent) + Send + Sync + 'static,
) -> mpsc::Receiver<Result<Vec<u8>, HopError>> {
    let ((tx, rx), body, c) = (
        mpsc::channel(),
        Arc::new(Mutex::new(Vec::new())),
        client.clone(),
    );
    client.start(
        id,
        r,
        Arc::new(move |ev| {
            on_ev(&ev);
            match ev {
                HopEvent::Chunk { bytes, done } => {
                    body.lock().unwrap().extend_from_slice(&bytes);
                    if done {
                        let _ = tx.send(Ok(std::mem::take(&mut *body.lock().unwrap())));
                    } else {
                        c.read_next(id);
                    }
                }
                HopEvent::FileDone { .. } => {
                    let _ = tx.send(Ok(Vec::new()));
                }
                HopEvent::Failed(e) => {
                    let _ = tx.send(Err(e));
                }
                _ => {}
            }
        }),
    );
    rx
}

pub(super) fn run_stream(
    client: &Arc<dyn AsyncHttpClient>,
    id: u64,
    r: HopRequest,
) -> mpsc::Receiver<Result<Vec<u8>, HopError>> {
    run_with_hook(client, id, r, |_| {})
}

#[derive(Clone, Copy)]
pub(super) enum H2Mode {
    OneByte,
    Multiplexed(usize),
    Large(usize),
}

fn h2_write(w: &mut impl Write, ft: u8, fl: u8, sid: u32, p: &[u8]) -> std::io::Result<()> {
    let n = p.len();
    let h = [
        (n >> 16) as u8,
        (n >> 8) as u8,
        n as u8,
        ft,
        fl,
        ((sid >> 24) & 0x7f) as u8,
        (sid >> 16) as u8,
        (sid >> 8) as u8,
        sid as u8,
    ];
    w.write_all(&h)?;
    if !p.is_empty() {
        w.write_all(p)?;
    }
    Ok(())
}

fn h2_read(r: &mut impl Read) -> std::io::Result<(u8, u8, u32, Vec<u8>)> {
    let mut h = [0u8; 9];
    r.read_exact(&mut h)?;
    let n = ((h[0] as usize) << 16) | ((h[1] as usize) << 8) | (h[2] as usize);
    let sid = u32::from_be_bytes([h[5] & 0x7f, h[6], h[7], h[8]]);
    let mut p = vec![0u8; n];
    if n > 0 {
        r.read_exact(&mut p)?;
    }
    Ok((h[3], h[4], sid, p))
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
    let mut pre = [0u8; 24];
    if s.read_exact(&mut pre).is_err()
        || &pre != b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n"
        || h2_write(&mut s, 4, 0, 0, &[0, 3, 0, 0, 0, 128]).is_err()
        || s.flush().is_err()
    {
        return;
    }
    let (mut multi, mut cwin, mut iwin) = (Vec::new(), 65_535i64, 65_535i64);
    let (mut swins, mut rem_map, blk) = (BTreeMap::new(), BTreeMap::new(), vec![b'H'; 16_384]);

    loop {
        if !rem_map.is_empty() {
            let mut sent = false;
            for sid in rem_map.keys().copied().collect::<Vec<_>>() {
                while cwin > 0 {
                    let (sw, rem) = (
                        *swins.get(&sid).unwrap_or(&iwin),
                        *rem_map.get(&sid).unwrap_or(&0),
                    );
                    if sw <= 0 || rem == 0 {
                        break;
                    }
                    let take = rem.min(16_384).min(cwin as usize).min(sw as usize);
                    let done = take == rem;
                    if h2_write(&mut s, 0, u8::from(done), sid, &blk[..take]).is_err() {
                        return;
                    }
                    cwin -= take as i64;
                    swins.insert(sid, sw - take as i64);
                    if done {
                        rem_map.remove(&sid);
                    } else {
                        rem_map.insert(sid, rem - take);
                    }
                    sent = true;
                }
            }
            if sent && s.flush().is_err() {
                return;
            }
        }
        let Ok((ft, fl, sid, p)) = h2_read(&mut s) else {
            break;
        };
        match ft {
            4 if fl & 1 == 0 => {
                for c in p.chunks_exact(6) {
                    if u16::from_be_bytes([c[0], c[1]]) == 4 {
                        let v = i64::from(u32::from_be_bytes([c[2], c[3], c[4], c[5]]));
                        for w in swins.values_mut() {
                            *w += v - iwin;
                        }
                        iwin = v;
                    }
                }
                if h2_write(&mut s, 4, 1, 0, &[]).is_err() || s.flush().is_err() {
                    return;
                }
            }
            6 if fl & 1 == 0 => {
                if h2_write(&mut s, 6, 1, 0, &p).is_err() || s.flush().is_err() {
                    return;
                }
            }
            8 if p.len() == 4 => {
                let inc = i64::from(u32::from_be_bytes(p[..4].try_into().unwrap()) & 0x7fff_ffff);
                if sid == 0 {
                    cwin += inc;
                } else {
                    *swins.entry(sid).or_insert(iwin) += inc;
                }
            }
            1 => match mode {
                H2Mode::OneByte => {
                    if h2_write(&mut s, 1, 4, sid, &[0x88]).is_err()
                        || h2_write(&mut s, 0, 1, sid, b"x").is_err()
                        || s.flush().is_err()
                    {
                        return;
                    }
                }
                H2Mode::Multiplexed(target) => {
                    multi.push(sid);
                    if multi.len() == target {
                        for &st in &multi {
                            if h2_write(&mut s, 1, 4, st, &[0x88]).is_err() {
                                return;
                            }
                        }
                        let _ = s.flush();
                        for r in 0..4u8 {
                            for &st in &multi {
                                if h2_write(
                                    &mut s,
                                    0,
                                    u8::from(r == 3),
                                    st,
                                    format!("s{st}-r{r};").as_bytes(),
                                )
                                .is_err()
                                {
                                    return;
                                }
                            }
                            let _ = s.flush();
                        }
                        multi.clear();
                    }
                }
                H2Mode::Large(total) => {
                    if h2_write(&mut s, 1, 4, sid, &[0x88]).is_err() {
                        return;
                    }
                    swins.entry(sid).or_insert(iwin);
                    rem_map.insert(sid, total);
                }
            },
            7 => break,
            _ => {}
        }
    }
}

fn serve_h1<S: Read + Write>(stream: S, big_len: usize, blk: &[u8]) {
    let (mut rd, mut scratch) = (
        BufReader::with_capacity(64 * 1024, stream),
        vec![0u8; 256 * 1024],
    );
    loop {
        let mut line = String::new();
        if rd.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let mut cl = 0usize;
        loop {
            let mut h = String::new();
            if rd.read_line(&mut h).unwrap_or(0) == 0 {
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
            if rd.read_exact(&mut scratch[..want]).is_err() {
                return;
            }
            left -= want;
        }
        let w = rd.get_mut();
        let res = if line.contains("/1b") {
            w.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx")
        } else if line.contains("/upload") {
            let b = cl.to_string();
            write!(
                w,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{b}",
                b.len()
            )
        } else {
            let mut ok = write!(w, "HTTP/1.1 200 OK\r\nContent-Length: {big_len}\r\n\r\n");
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
    let (big, blk) = (64 * 1024 * 1024usize, Arc::new(vec![b'L'; 256 * 1024]));
    let (b1, b2, tls_cfg) = (blk.clone(), blk.clone(), tls_server_config(&[b"http/1.1"]));
    let h1_srv = TestServer::start(move |s| serve_h1(s, big, &b1));
    let tls_srv = TestServer::start(move |tcp| {
        if let Ok(c) = ServerConnection::new(tls_cfg.clone()) {
            serve_h1(StreamOwned::new(c, tcp), big, &b2);
        }
    });
    let (h2_1b, h2_64m) = (
        start_h2_server(H2Mode::OneByte),
        start_h2_server(H2Mode::Large(big)),
    );

    let (api, ca) = (SoupApi::load().unwrap(), ca_pem_path());
    let ca_c = CString::new(ca.as_os_str().as_encoded_bytes()).unwrap();
    let dctx = unsafe { (api.g_main_context_new)() };
    unsafe { (api.g_main_context_push_thread_default)(dctx) };
    let dsess = unsafe {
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
        let mut err = ptr::null_mut();
        let db = (api.g_tls_file_database_new)(ca_c.as_ptr(), &mut err);
        (api.soup_session_set_tls_database)(s, db);
        (api.g_object_unref)(db);
        s
    };
    let exact: Arc<dyn AsyncHttpClient> = open_with_options(Some(&ca), 60_000).unwrap();
    let next_id = AtomicUsize::new(1);

    let direct_get = |url: &str, expect: usize| -> f64 {
        let (url_c, mut buf, t0) = (
            CString::new(url).unwrap(),
            vec![0u8; 256 * 1024],
            Instant::now(),
        );
        unsafe {
            let msg = (api.soup_message_new)(c"GET".as_ptr(), url_c.as_ptr());
            (api.soup_message_add_flags)(
                msg,
                SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
            );
            let mut err = ptr::null_mut();
            let st = (api.soup_session_send)(dsess, msg, ptr::null_mut(), &mut err);
            assert!(err.is_null() && !st.is_null());
            let mut total = 0;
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
            assert_eq!(total, expect);
            (api.g_object_unref)(st);
            (api.g_object_unref)(msg);
        }
        t0.elapsed().as_secs_f64() * 1e6
    };

    let exact_get = |scheme: &str, port: u16, path: &str, expect: usize| -> f64 {
        let (id, got, t0) = (
            next_id.fetch_add(1, Ordering::Relaxed) as u64,
            Arc::new(AtomicUsize::new(0)),
            Instant::now(),
        );
        let (gc, c, (tx, rx)) = (got.clone(), exact.clone(), mpsc::channel());
        exact.start(
            id,
            req(HttpMethod::Get, scheme, port, path),
            Arc::new(move |ev| match ev {
                HopEvent::Chunk { bytes, done } => {
                    gc.fetch_add(bytes.len(), Ordering::Relaxed);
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
        assert_eq!(got.load(Ordering::Relaxed), expect);
        t0.elapsed().as_secs_f64() * 1e6
    };

    let ul_chunk = vec![b'U'; 256 * 1024];
    let direct_ul = || -> f64 {
        let (url_c, t0) = (
            CString::new(format!("https://127.0.0.1:{}/upload", tls_srv.port)).unwrap(),
            Instant::now(),
        );
        let (rd, wr) = create_nonblocking_pipe(1024 * 1024).unwrap();
        let (gs, msg) = unsafe {
            (
                (api.g_unix_input_stream_new)(rd.into_raw_fd(), 1),
                (api.soup_message_new)(c"PUT".as_ptr(), url_c.as_ptr()),
            )
        };
        unsafe {
            (api.soup_message_add_flags)(
                msg,
                SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
            );
            (api.soup_message_set_request_body)(msg, ptr::null(), gs, big as isize);
            (api.g_object_unref)(gs);
        }
        let chunk = ul_chunk.clone();
        let feeder = thread::spawn(move || {
            let mut f = std::fs::File::from(wr);
            for _ in 0..(big / chunk.len()) {
                let mut off = 0;
                while off < chunk.len() {
                    match f.write(&chunk[off..]) {
                        Ok(n) => off += n,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::yield_now(),
                        Err(_) => return,
                    }
                }
            }
        });
        unsafe {
            let mut err = ptr::null_mut();
            let st = (api.soup_session_send)(dsess, msg, ptr::null_mut(), &mut err);
            feeder.join().unwrap();
            assert!(err.is_null() && !st.is_null());
            let mut rep = [0u8; 64];
            let n = (api.g_input_stream_read)(
                st,
                rep.as_mut_ptr().cast(),
                rep.len(),
                ptr::null_mut(),
                &mut err,
            );
            assert!(err.is_null() && n > 0 && &rep[..n as usize] == big.to_string().as_bytes());
            (api.g_object_unref)(st);
            (api.g_object_unref)(msg);
        }
        t0.elapsed().as_secs_f64() * 1e6
    };

    let exact_ul = || -> f64 {
        let (id, sent, c, t0) = (
            next_id.fetch_add(1, Ordering::Relaxed) as u64,
            Arc::new(AtomicUsize::new(0)),
            exact.clone(),
            Instant::now(),
        );
        let mut r = req(HttpMethod::Put, "https", tls_srv.port, "/upload");
        r.body = HopBody::Stream {
            length: Some(big as u64),
        };
        let rx = run_with_hook(&exact, id, r, move |ev| {
            if let HopEvent::BodyWant { max_bytes } = *ev {
                let prev = sent.load(Ordering::Relaxed);
                if prev < big {
                    let take = max_bytes.min(big - prev);
                    sent.store(prev + take, Ordering::Relaxed);
                    c.push_body(id, vec![b'U'; take], prev + take == big);
                }
            }
        });
        rx.recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
        t0.elapsed().as_secs_f64() * 1e6
    };

    let run_pair = |label: &str,
                    rounds: usize,
                    acc: &AtomicUsize,
                    d: &dyn Fn() -> f64,
                    e: &dyn Fn() -> f64| {
        let _ = (d(), e());
        let before = acc.load(Ordering::Relaxed);
        let (mut ds, mut es) = (Vec::with_capacity(rounds), Vec::with_capacity(rounds));
        for i in 0..rounds {
            if i % 2 == 0 {
                ds.push(d());
                es.push(e());
            } else {
                es.push(e());
                ds.push(d());
            }
        }
        ds.sort_by(f64::total_cmp);
        es.sort_by(f64::total_cmp);
        let (dm, em) = (ds[ds.len() / 2], es[es.len() / 2]);
        println!("[SOUP_INTERLEAVED] {label} direct={dm:.1}us exact={em:.1}us ratio={:.2}% delta={:+.1}us new_conns={}", (em / dm) * 100.0, em - dm, acc.load(Ordering::Relaxed) - before);
    };

    for (label, scheme, port, path, len, rounds, acc) in [
        (
            "loopback_h1_1b",
            "http",
            h1_srv.port,
            "/1b",
            1,
            30,
            &h1_srv.accepted,
        ),
        (
            "loopback_h1_64m",
            "http",
            h1_srv.port,
            "/64m",
            big,
            5,
            &h1_srv.accepted,
        ),
        (
            "tls_h1_1b",
            "https",
            tls_srv.port,
            "/1b",
            1,
            30,
            &tls_srv.accepted,
        ),
        (
            "tls_h1_64m",
            "https",
            tls_srv.port,
            "/64m",
            big,
            5,
            &tls_srv.accepted,
        ),
        (
            "tls_h2_1b",
            "https",
            h2_1b.port,
            "/1b",
            1,
            30,
            &h2_1b.accepted,
        ),
        (
            "tls_h2_64m",
            "https",
            h2_64m.port,
            "/64m",
            big,
            5,
            &h2_64m.accepted,
        ),
    ] {
        let url = format!("{scheme}://127.0.0.1:{port}{path}");
        run_pair(label, rounds, acc, &|| direct_get(&url, len), &|| {
            exact_get(scheme, port, path, len)
        });
    }
    run_pair("tls_h1_ul_64m", 5, &tls_srv.accepted, &direct_ul, &exact_ul);

    unsafe {
        (api.g_object_unref)(dsess);
        (api.g_main_context_pop_thread_default)(dctx);
        (api.g_main_context_unref)(dctx);
    }
    drop(exact);
}
