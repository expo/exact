//! Minimal zero-dependency RFC 7540 HTTP/2 over TLS 1.3 test server and interleaved loopback /
//! TLS 1.3 / HTTP/2 benchmarks comparing Exact `SoupClient` against direct `libsoup-3.0` (B.21).

use super::soup::open_with_options;
use super::soup_ffi::{
    create_nonblocking_pipe, GError, SoupApi, SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
    SOUP_MESSAGE_NO_REDIRECT,
};
use exact_grants::{HttpMethod, Origin};
use exact_service_http::{AsyncHttpClient, HopBody, HopDest, HopEvent, HopRequest, HopTimeout};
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
        mpsc, Arc,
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

#[derive(Clone, Copy)]
pub(super) enum H2Mode {
    OneByte,
    Multiplexed(usize),
    Large(usize),
}

pub(super) struct H2Server {
    pub(super) port: u16,
    pub(super) accepted: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for H2Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn h2_write_frame(
    w: &mut impl Write,
    ftype: u8,
    flags: u8,
    stream_id: u32,
    payload: &[u8],
) -> std::io::Result<()> {
    let len = payload.len();
    let hdr = [
        ((len >> 16) & 0xff) as u8,
        ((len >> 8) & 0xff) as u8,
        (len & 0xff) as u8,
        ftype,
        flags,
        ((stream_id >> 24) & 0x7f) as u8,
        ((stream_id >> 16) & 0xff) as u8,
        ((stream_id >> 8) & 0xff) as u8,
        (stream_id & 0xff) as u8,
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
    let ftype = hdr[3];
    let flags = hdr[4];
    let sid = (((hdr[5] & 0x7f) as u32) << 24)
        | ((hdr[6] as u32) << 16)
        | ((hdr[7] as u32) << 8)
        | (hdr[8] as u32);
    let mut payload = vec![0u8; len];
    if len > 0 {
        r.read_exact(&mut payload)?;
    }
    Ok((ftype, flags, sid, payload))
}

pub(super) fn start_h2_server(mode: H2Mode) -> H2Server {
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
    cfg.alpn_protocols = vec![b"h2".to_vec()];
    let tls_cfg = Arc::new(cfg);

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = Arc::new(AtomicUsize::new(0));
    let acc_s = accepted.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_s = stop.clone();

    let handle = thread::spawn(move || {
        for incoming in listener.incoming() {
            if stop_s.load(Ordering::Relaxed) {
                break;
            }
            let Ok(tcp) = incoming else { continue };
            acc_s.fetch_add(1, Ordering::Relaxed);
            let _ = tcp.set_nodelay(true);
            let cfg = tls_cfg.clone();
            thread::spawn(move || {
                let Ok(conn) = ServerConnection::new(cfg) else {
                    return;
                };
                serve_h2_conn(StreamOwned::new(conn, tcp), mode);
            });
        }
    });
    H2Server {
        port,
        accepted,
        stop,
        handle: Some(handle),
    }
}

fn serve_h2_conn(mut s: StreamOwned<ServerConnection, TcpStream>, mode: H2Mode) {
    let mut preface = [0u8; 24];
    if s.read_exact(&mut preface).is_err() || &preface != b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n" {
        return;
    }
    let settings = [0u8, 3, 0, 0, 0, 128];
    if h2_write_frame(&mut s, 0x04, 0, 0, &settings).is_err() || s.flush().is_err() {
        return;
    }
    let mut pending_multi: Vec<u32> = Vec::new();
    let mut conn_win: i64 = 65_535;
    let mut stream_wins: BTreeMap<u32, i64> = BTreeMap::new();
    let mut large_rem: BTreeMap<u32, usize> = BTreeMap::new();
    let mut init_win: i64 = 65_535;
    let block = vec![b'H'; 16_384];

    loop {
        if !large_rem.is_empty() {
            let mut progressed = false;
            let sids: Vec<u32> = large_rem.keys().copied().collect();
            for sid in sids {
                while conn_win > 0 {
                    let sw = *stream_wins.get(&sid).unwrap_or(&init_win);
                    let rem = *large_rem.get(&sid).unwrap_or(&0);
                    if sw <= 0 || rem == 0 {
                        break;
                    }
                    let take = rem.min(16_384).min(conn_win as usize).min(sw as usize);
                    let done = take == rem;
                    let flags = if done { 0x01 } else { 0x00 };
                    if h2_write_frame(&mut s, 0x00, flags, sid, &block[..take]).is_err() {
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
            0x04 => {
                if flags & 0x01 == 0 {
                    for chunk in payload.chunks_exact(6) {
                        let id = u16::from_be_bytes([chunk[0], chunk[1]]);
                        let val = u32::from_be_bytes([chunk[2], chunk[3], chunk[4], chunk[5]]);
                        if id == 4 {
                            let delta = i64::from(val) - init_win;
                            init_win = i64::from(val);
                            for w in stream_wins.values_mut() {
                                *w += delta;
                            }
                        }
                    }
                    if h2_write_frame(&mut s, 0x04, 0x01, 0, &[]).is_err() || s.flush().is_err() {
                        return;
                    }
                }
            }
            0x06 => {
                if flags & 0x01 == 0 {
                    if h2_write_frame(&mut s, 0x06, 0x01, 0, &payload).is_err()
                        || s.flush().is_err()
                    {
                        return;
                    }
                }
            }
            0x08 => {
                if payload.len() == 4 {
                    let inc = i64::from(
                        u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]])
                            & 0x7fff_ffff,
                    );
                    if sid == 0 {
                        conn_win += inc;
                    } else {
                        *stream_wins.entry(sid).or_insert(init_win) += inc;
                    }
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
                                let last = round == 3;
                                let chunk = format!("s{st}-r{round};");
                                if h2_write_frame(
                                    &mut s,
                                    0x00,
                                    if last { 0x01 } else { 0x00 },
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
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            w.write_all(resp.as_bytes())
        } else {
            let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {big_len}\r\n\r\n");
            let mut ok = w.write_all(hdr.as_bytes());
            if ok.is_ok() {
                for _ in 0..(big_len / blk.len()) {
                    ok = w.write_all(blk);
                    if ok.is_err() {
                        break;
                    }
                }
            }
            ok
        };
        if res.is_err() || w.flush().is_err() {
            break;
        }
    }
}

fn start_tls_h1_server(
    big_len: usize,
) -> (
    u16,
    Arc<AtomicUsize>,
    Arc<AtomicBool>,
    thread::JoinHandle<()>,
) {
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
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    let tls_cfg = Arc::new(cfg);

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = Arc::new(AtomicUsize::new(0));
    let acc_s = accepted.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_s = stop.clone();
    let block = Arc::new(vec![b'T'; 256 * 1024]);

    let handle = thread::spawn(move || {
        for incoming in listener.incoming() {
            if stop_s.load(Ordering::Relaxed) {
                break;
            }
            let Ok(tcp) = incoming else { continue };
            acc_s.fetch_add(1, Ordering::Relaxed);
            let _ = tcp.set_nodelay(true);
            let cfg = tls_cfg.clone();
            let blk = block.clone();
            thread::spawn(move || {
                let Ok(conn) = ServerConnection::new(cfg) else {
                    return;
                };
                serve_h1_stream(StreamOwned::new(conn, tcp), big_len, &blk);
            });
        }
    });
    (port, accepted, stop, handle)
}

#[test]
#[ignore = "interleaved loopback/TLS/HTTP2 benchmark vs direct libsoup; run --release -- --ignored --nocapture"]
fn bench_linux_soup_vs_direct_loopback_tls_h2() {
    let big_len = 64 * 1024 * 1024usize;
    let h1_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let h1_port = h1_listener.local_addr().unwrap().port();
    let h1_acc = Arc::new(AtomicUsize::new(0));
    let h1_acc_s = h1_acc.clone();
    let h1_stop = Arc::new(AtomicBool::new(false));
    let h1_stop_s = h1_stop.clone();
    let h1_srv = thread::spawn(move || {
        let block = Arc::new(vec![b'L'; 256 * 1024]);
        for incoming in h1_listener.incoming() {
            if h1_stop_s.load(Ordering::Relaxed) {
                break;
            }
            let Ok(s) = incoming else { continue };
            h1_acc_s.fetch_add(1, Ordering::Relaxed);
            let _ = s.set_nodelay(true);
            let blk = block.clone();
            thread::spawn(move || serve_h1_stream(s, big_len, &blk));
        }
    });

    let (tls_port, tls_acc, tls_stop, tls_srv) = start_tls_h1_server(big_len);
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
        let auth_type = (api.soup_auth_manager_get_type)();
        (api.soup_session_remove_feature_by_type)(s, auth_type);
        let mut err: *mut GError = ptr::null_mut();
        let db = (api.g_tls_file_database_new)(ca_c.as_ptr(), &mut err);
        (api.soup_session_set_tls_database)(s, db);
        (api.g_object_unref)(db);
        s
    };
    let exact_client = open_with_options(Some(&ca), 60_000).unwrap();

    let direct_get = |url: &str, expect_len: usize| -> f64 {
        let url_c = CString::new(url).unwrap();
        let mut buf = vec![0u8; 256 * 1024];
        let t0 = Instant::now();
        let msg = unsafe { (api.soup_message_new)(c"GET".as_ptr(), url_c.as_ptr()) };
        unsafe {
            (api.soup_message_add_flags)(
                msg,
                SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE,
            );
        }
        let mut err: *mut GError = ptr::null_mut();
        let st = unsafe { (api.soup_session_send)(direct_sess, msg, ptr::null_mut(), &mut err) };
        assert!(err.is_null() && !st.is_null());
        let mut total = 0usize;
        loop {
            let n = unsafe {
                (api.g_input_stream_read)(
                    st,
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    ptr::null_mut(),
                    &mut err,
                )
            };
            assert!(err.is_null() && n >= 0);
            if n == 0 {
                break;
            }
            total += n as usize;
        }
        assert_eq!(total, expect_len);
        unsafe {
            (api.g_object_unref)(st);
            (api.g_object_unref)(msg);
        }
        t0.elapsed().as_secs_f64() * 1e6
    };

    let next_id = AtomicUsize::new(1);
    let exact_get = |url: &str, port: u16, scheme: &str, expect_len: usize| -> f64 {
        let id = next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let (tx, rx) = mpsc::channel();
        let got = Arc::new(AtomicUsize::new(0));
        let got_cb = got.clone();
        let c = exact_client.clone();
        let t0 = Instant::now();
        exact_client.start(
            id,
            HopRequest {
                url: url.to_owned(),
                origin: Origin::new(scheme, "127.0.0.1", port),
                method: HttpMethod::Get,
                headers: Vec::new(),
                body: HopBody::Empty,
                dest: HopDest::Stream,
                timeout: HopTimeout::Idle,
                writes: false,
                report_progress: false,
                tag: 0,
            },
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
        let url_c = CString::new(format!("https://127.0.0.1:{tls_port}/upload")).unwrap();
        let t0 = Instant::now();
        let (reader, writer) = create_nonblocking_pipe(1024 * 1024).unwrap();
        let rfd = reader.into_raw_fd();
        let gstream = unsafe { (api.g_unix_input_stream_new)(rfd, 1) };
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
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::yield_now();
                        }
                        Err(_) => return,
                    }
                }
            }
        });
        let mut err: *mut GError = ptr::null_mut();
        let st = unsafe { (api.soup_session_send)(direct_sess, msg, ptr::null_mut(), &mut err) };
        feeder.join().unwrap();
        assert!(err.is_null() && !st.is_null());
        let mut reply = [0u8; 64];
        let n = unsafe {
            (api.g_input_stream_read)(
                st,
                reply.as_mut_ptr().cast(),
                reply.len(),
                ptr::null_mut(),
                &mut err,
            )
        };
        assert!(err.is_null() && n > 0);
        assert_eq!(&reply[..n as usize], format!("{big_len}").as_bytes());
        unsafe {
            (api.g_object_unref)(st);
            (api.g_object_unref)(msg);
        }
        t0.elapsed().as_secs_f64() * 1e6
    };

    let exact_ul_64m = || -> f64 {
        let id = next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let (tx, rx) = mpsc::channel();
        let sent = Arc::new(AtomicUsize::new(0));
        let c = exact_client.clone();
        let t0 = Instant::now();
        exact_client.start(
            id,
            HopRequest {
                url: format!("https://127.0.0.1:{tls_port}/upload"),
                origin: Origin::new("https", "127.0.0.1", tls_port),
                method: HttpMethod::Put,
                headers: Vec::new(),
                body: HopBody::Stream {
                    length: Some(big_len as u64),
                },
                dest: HopDest::Stream,
                timeout: HopTimeout::Idle,
                writes: true,
                report_progress: false,
                tag: 0,
            },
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

    let median = |v: &mut [f64]| -> f64 {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };

    for (label, url, port, scheme, len, rounds, acc) in [
        (
            "loopback_h1_1b",
            format!("http://127.0.0.1:{h1_port}/1b"),
            h1_port,
            "http",
            1usize,
            30usize,
            &h1_acc,
        ),
        (
            "loopback_h1_64m",
            format!("http://127.0.0.1:{h1_port}/64m"),
            h1_port,
            "http",
            big_len,
            5usize,
            &h1_acc,
        ),
        (
            "tls_h1_1b",
            format!("https://127.0.0.1:{tls_port}/1b"),
            tls_port,
            "https",
            1usize,
            30usize,
            &tls_acc,
        ),
        (
            "tls_h1_64m",
            format!("https://127.0.0.1:{tls_port}/64m"),
            tls_port,
            "https",
            big_len,
            5usize,
            &tls_acc,
        ),
        (
            "tls_h2_1b",
            format!("https://127.0.0.1:{}/1b", h2_1b.port),
            h2_1b.port,
            "https",
            1usize,
            30usize,
            &h2_1b.accepted,
        ),
        (
            "tls_h2_64m",
            format!("https://127.0.0.1:{}/64m", h2_64m.port),
            h2_64m.port,
            "https",
            big_len,
            5usize,
            &h2_64m.accepted,
        ),
    ] {
        let _ = direct_get(&url, len);
        let _ = exact_get(&url, port, scheme, len);
        let acc_before = acc.load(Ordering::Relaxed);
        let (mut d_samples, mut e_samples) =
            (Vec::with_capacity(rounds), Vec::with_capacity(rounds));
        for i in 0..rounds {
            if i % 2 == 0 {
                d_samples.push(direct_get(&url, len));
                e_samples.push(exact_get(&url, port, scheme, len));
            } else {
                e_samples.push(exact_get(&url, port, scheme, len));
                d_samples.push(direct_get(&url, len));
            }
        }
        let new_conns = acc.load(Ordering::Relaxed) - acc_before;
        let dm = median(&mut d_samples);
        let em = median(&mut e_samples);
        println!(
            "[SOUP_INTERLEAVED] {label} direct={dm:.1}us exact={em:.1}us ratio={:.2}% delta={:+.1}us new_conns={new_conns}",
            (em / dm) * 100.0,
            em - dm
        );
    }

    // Interleaved 64 MiB streaming upload benchmark over TLS 1.3.
    let _ = direct_ul_64m();
    let _ = exact_ul_64m();
    let (mut du, mut eu) = (Vec::with_capacity(5), Vec::with_capacity(5));
    for i in 0..5 {
        if i % 2 == 0 {
            du.push(direct_ul_64m());
            eu.push(exact_ul_64m());
        } else {
            eu.push(exact_ul_64m());
            du.push(direct_ul_64m());
        }
    }
    let dm = median(&mut du);
    let em = median(&mut eu);
    println!(
        "[SOUP_INTERLEAVED] tls_h1_ul_64m direct={dm:.1}us exact={em:.1}us ratio={:.2}% delta={:+.1}us",
        (em / dm) * 100.0,
        em - dm
    );

    unsafe {
        (api.g_object_unref)(direct_sess);
        (api.g_main_context_pop_thread_default)(direct_ctx);
        (api.g_main_context_unref)(direct_ctx);
    }
    drop(exact_client);
    h1_stop.store(true, Ordering::Relaxed);
    tls_stop.store(true, Ordering::Relaxed);
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, h1_port));
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, tls_port));
    h1_srv.join().unwrap();
    tls_srv.join().unwrap();
}
