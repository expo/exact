use exact_app::{files, http, join_all, socket, spawn, Error};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

const LOOPBACK_PORT: u16 = 18440;
const ONE_GIB: usize = 1024 * 1024 * 1024;
const WS_COUNT: usize = 10_000;
const OPEN_SOCKETS: usize = 100;

struct BenchApp {
    loopback_started: AtomicBool,
}

impl Default for BenchApp {
    fn default() -> Self {
        Self {
            loopback_started: AtomicBool::new(false),
        }
    }
}

exact_app::export!(BenchApp: runBench);

impl BenchApp {
    async fn run_bench(&self, op: String, base_url: String) -> Result<String, Error> {
        let base = base_url.trim().trim_end_matches('/').to_owned();
        if base.starts_with("http://127.0.0.1:18440") {
            self.ensure_loopback_server()?;
        }
        let ws_base = to_ws_url(&base);
        let report = match op.as_str() {
            "verify" => run_verify(&base, &ws_base).await?,
            "dl1g" => bench_dl_1gb(&base).await?,
            "ul1g" => bench_ul_1gb(&base).await?,
            "ws10k" => bench_ws_10k(&ws_base).await?,
            "ws100" => bench_ws_100(&ws_base).await?,
            "http200" => bench_http_latency_and_200(&base).await?,
            "all" => {
                let mut lines = Vec::new();
                lines.push(run_verify(&base, &ws_base).await?);
                lines.push(bench_http_latency_and_200(&base).await?);
                lines.push(bench_ws_10k(&ws_base).await?);
                lines.push(bench_ws_100(&ws_base).await?);
                lines.push(bench_dl_1gb(&base).await?);
                lines.push(bench_ul_1gb(&base).await?);
                lines.join("\n")
            }
            other => return Err(Error::code("E_BAD_OP", other)),
        };
        eprintln!("[EXACT_SOCKETS_BENCH]\n{report}\n[/EXACT_SOCKETS_BENCH]");
        log_platform(&report);
        let _ = files::private::write("bench_report.txt", report.as_bytes()).await;
        Ok(report)
    }

    fn ensure_loopback_server(&self) -> Result<(), Error> {
        if self.loopback_started.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, LOOPBACK_PORT)) {
            Ok(l) => l,
            Err(_) => return Ok(()),
        };
        std::thread::spawn(move || {
            for incoming in listener.incoming() {
                if let Ok(stream) = incoming {
                    let _ = stream.set_nodelay(true);
                    std::thread::spawn(move || serve_conn(stream));
                }
            }
        });
        Ok(())
    }
}

fn to_ws_url(http_url: &str) -> String {
    if let Some(rest) = http_url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = http_url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        http_url.to_owned()
    }
}

fn log_platform(report: &str) {
    #[cfg(target_os = "android")]
    unsafe {
        use std::ffi::c_char;
        unsafe extern "C" {
            fn dlopen(filename: *const c_char, flag: i32) -> *mut std::ffi::c_void;
            fn dlsym(handle: *mut std::ffi::c_void, symbol: *const c_char)
                -> *mut std::ffi::c_void;
        }
        let lib = dlopen(c"liblog.so".as_ptr(), 1);
        if !lib.is_null() {
            let sym = dlsym(lib, c"__android_log_write".as_ptr());
            if !sym.is_null() {
                let write_log: unsafe extern "C" fn(i32, *const c_char, *const c_char) -> i32 =
                    std::mem::transmute(sym);
                for line in report.lines() {
                    if let Ok(c) = std::ffi::CString::new(line) {
                        write_log(4, c"ExactSocketsBench".as_ptr(), c.as_ptr());
                    }
                }
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = report;
}

fn peak_rss_mib() -> f64 {
    #[cfg(unix)]
    unsafe {
        #[repr(C)]
        struct Timeval {
            tv_sec: isize,
            tv_usec: isize,
        }
        #[repr(C)]
        struct Rusage {
            ru_utime: Timeval,
            ru_stime: Timeval,
            ru_maxrss: isize,
            rest: [isize; 13],
        }
        unsafe extern "C" {
            fn getrusage(who: i32, usage: *mut Rusage) -> i32;
        }
        let mut ru: Rusage = std::mem::zeroed();
        if getrusage(0, &mut ru) == 0 {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                return ru.ru_maxrss as f64 / (1024.0 * 1024.0);
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                return ru.ru_maxrss as f64 / 1024.0;
            }
        }
    }
    0.0
}

async fn run_verify(base: &str, ws_base: &str) -> Result<String, Error> {
    // 1. Streaming reply + >300 response headers.
    let mut r = http::get(format!("{base}/headers320")).open().await?;
    let hcount = r.headers.len();
    let mut bytes = 0usize;
    while let Some(chunk) = r.chunk().await? {
        bytes += chunk.len();
    }
    if hcount < 300 {
        return Err(Error::code(
            "E_HDR",
            format!("expected >=300 headers, got {hcount}"),
        ));
    }

    // 2. Streaming upload + file upload + file download.
    let (tx, body) = http::body_channel();
    spawn(async move {
        let _ = tx.send(b"hello-stream-").await;
        let _ = tx.send(b"upload").await;
        tx.close();
    });
    let up = http::post(format!("{base}/upload"))
        .body_stream(body)
        .send()
        .await?;
    let up_text = String::from_utf8_lossy(&up.body).into_owned();

    files::private::write("bench_probe.bin", b"0123456789abcdef").await?;
    let rf = http::put(format!("{base}/upload"))
        .body_file_range("bench_probe.bin", 4, 8)
        .send()
        .await?;
    let rf_text = String::from_utf8_lossy(&rf.body).into_owned();

    let saved = http::get(format!("{base}/small"))
        .save_to_file("bench_saved.bin")
        .await?;

    // 3. Background transfer start + status.
    let bg = http::background_download(format!("{base}/small"), "bench_bg.bin")
        .id("bench-bg-1")
        .start()
        .await?;

    // 4. WebSocket round-trip + custom header + subprotocol + close code.
    let sock = socket::connect(format!("{ws_base}/ws"))
        .header("X-Bench", "yes")
        .protocol("bench.v1")
        .await?;
    let proto = sock.protocol().to_owned();
    sock.send_text("hello-ws").await?;
    let echoed = match sock.recv().await? {
        Some(socket::Message::Text(t)) => t,
        other => return Err(Error::code("E_WS", format!("unexpected {other:?}"))),
    };
    let closed = sock.close(4001, "ok").await?;

    // 5. Raw TCP & UDP loopback via std::net + blocking.
    let tcp_udp = exact_app::blocking(|| -> Result<String, String> {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        let a = l.local_addr().map_err(|e| e.to_string())?;
        let th = std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut b = [0u8; 8];
                if let Ok(n) = s.read(&mut b) {
                    let _ = s.write_all(&b[..n]);
                }
            }
        });
        let mut c = TcpStream::connect(a).map_err(|e| e.to_string())?;
        c.write_all(b"ok").map_err(|e| e.to_string())?;
        let mut b = [0u8; 8];
        let n = c.read(&mut b).map_err(|e| e.to_string())?;
        let _ = th.join();
        let u1 = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        let u2 = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        u2.send_to(b"u", u1.local_addr().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let (un, _) = u1.recv_from(&mut b).map_err(|e| e.to_string())?;
        Ok(format!("tcp={n}B udp={un}B"))
    })
    .await?
    .map_err(|e| Error::code("E_NET", e))?;

    Ok(format!(
        "VERIFY OK: hdrs={hcount} ({bytes}B) stream_up={up_text} range_up={rf_text} dl={}B bg={} ws={proto}:{echoed}:{} {tcp_udp} rss={:.1}MiB",
        saved.bytes_written, bg.id, closed.code, peak_rss_mib()
    ))
}

async fn bench_http_latency_and_200(base: &str) -> Result<String, Error> {
    // Warm up connection pool.
    let _ = http::get(format!("{base}/1b")).send().await?;

    let mut samples_ms = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        let r = http::get(format!("{base}/1b")).send().await?;
        if r.status != 200 {
            return Err(Error::code("E_HTTP", format!("status {}", r.status)));
        }
        samples_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    samples_ms.sort_by(f64::total_cmp);
    let med1 = samples_ms[samples_ms.len() / 2];

    let t0 = Instant::now();
    let futs = (0..200).map(|_| http::get(format!("{base}/1b")).send());
    let replies = join_all(futs).await;
    let ms200 = t0.elapsed().as_secs_f64() * 1000.0;
    for r in replies {
        if r?.status != 200 {
            return Err(Error::code("E_HTTP", "non-200 in 200-req batch"));
        }
    }

    let t0 = Instant::now();
    let h1_futs = (0..200).map(|_| http::get(format!("{base}/slow300")).send());
    let h1_replies = join_all(h1_futs).await;
    let ms_h1_300 = t0.elapsed().as_secs_f64() * 1000.0;
    for r in h1_replies {
        if r?.status != 200 {
            return Err(Error::code("E_HTTP", "non-200 in slow300 batch"));
        }
    }

    Ok(format!(
        "HTTP: 1req_med={med1:.2}ms 200x1B={ms200:.1}ms 200x300ms={ms_h1_300:.0}ms rss={:.1}MiB",
        peak_rss_mib()
    ))
}

async fn bench_dl_1gb(base: &str) -> Result<String, Error> {
    let t0 = Instant::now();
    let mut reply = http::get(format!("{base}/1gb")).no_timeout().open().await?;
    let mut total = 0usize;
    while let Some(chunk) = reply.chunk().await? {
        total += chunk.len();
    }
    let secs = t0.elapsed().as_secs_f64();
    let mib_s = (total as f64 / (1024.0 * 1024.0)) / secs.max(1e-6);
    Ok(format!(
        "DL 1GB: {}B in {:.3}s ({mib_s:.1} MiB/s) rss={:.1}MiB",
        total,
        secs,
        peak_rss_mib()
    ))
}

async fn bench_ul_1gb(base: &str) -> Result<String, Error> {
    let t0 = Instant::now();
    let (tx, body) = http::body_channel_len(ONE_GIB as u64);
    let chunk_size = 256 * 1024usize;
    let chunks = ONE_GIB / chunk_size;
    spawn(async move {
        let block = vec![b'U'; chunk_size];
        for _ in 0..chunks {
            if tx.send(block.clone()).await.is_err() {
                break;
            }
        }
        tx.close();
    });
    let reply = http::put(format!("{base}/upload"))
        .body_stream(body)
        .no_timeout()
        .send()
        .await?;
    let secs = t0.elapsed().as_secs_f64();
    let mib_s = (ONE_GIB as f64 / (1024.0 * 1024.0)) / secs.max(1e-6);
    let echoed = String::from_utf8_lossy(&reply.body);
    Ok(format!(
        "UL 1GB: status={} ({echoed}) in {:.3}s ({mib_s:.1} MiB/s) rss={:.1}MiB",
        reply.status,
        secs,
        peak_rss_mib()
    ))
}

async fn bench_ws_10k(ws_base: &str) -> Result<String, Error> {
    let sock = socket::connect(format!("{ws_base}/ws")).await?;
    let t0 = Instant::now();
    let (tx, rx) = sock.split();
    let closer = tx.clone();
    let sender = spawn(async move {
        for i in 0..WS_COUNT {
            let _ = tx.send_text(format!("m{i}")).await;
        }
        let _ = tx.flush().await;
    });
    let mut got = 0usize;
    while got < WS_COUNT {
        match rx.recv().await? {
            Some(socket::Message::Text(_)) => got += 1,
            Some(_) => {}
            None => return Err(Error::code("E_WS", format!("closed early at {got}"))),
        }
    }
    let _ = sender;
    let secs = t0.elapsed().as_secs_f64();
    let _ = closer.close(1000, "done").await;
    Ok(format!(
        "WS 10k each way: {got} msgs in {:.3}s ({:.0} round-trips/s) rss={:.1}MiB",
        secs,
        got as f64 / secs.max(1e-6),
        peak_rss_mib()
    ))
}

async fn bench_ws_100(ws_base: &str) -> Result<String, Error> {
    let t0 = Instant::now();
    let futs = (0..OPEN_SOCKETS).map(|i| socket::connect(format!("{ws_base}/ws?i={i}")));
    let results = join_all(futs).await;
    let mut sockets = Vec::with_capacity(OPEN_SOCKETS);
    for r in results {
        sockets.push(r?);
    }
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let rss_open = peak_rss_mib();
    let echo_futs = sockets.iter().enumerate().map(|(i, s)| async move {
        s.send_text(format!("s{i}")).await?;
        let _ = s.recv().await?;
        Ok::<(), socket::Error>(())
    });
    for r in join_all(echo_futs).await {
        r?;
    }
    let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
    for s in sockets {
        let _ = s.close(1000, "done").await;
    }
    Ok(format!(
        "WS 100 open: connect={open_ms:.1}ms total_echo={total_ms:.1}ms rss={rss_open:.1}MiB"
    ))
}

// ---------------------------------------------------------------------------
// Minimal embedded loopback HTTP/1.1 + RFC 6455 WebSocket server (zero deps)
// ---------------------------------------------------------------------------

fn serve_conn(stream: TcpStream) {
    let mut writer = match stream.try_clone() {
        Ok(w) => w,
        Err(_) => return,
    };
    let mut reader = BufReader::new(stream);
    loop {
        let mut req_line = String::new();
        if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
            break;
        }
        let mut parts = req_line.split_whitespace();
        let Some(_method) = parts.next() else { break };
        let Some(path) = parts.next() else { break };
        let mut content_len: usize = 0;
        let mut chunked = false;
        let mut ws_key: Option<String> = None;
        let mut ws_proto: Option<String> = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let t = line.trim_end_matches(['\r', '\n']);
            if t.is_empty() {
                break;
            }
            if let Some((k, v)) = t.split_once(':') {
                let v = v.trim();
                if k.eq_ignore_ascii_case("content-length") {
                    content_len = v.parse().unwrap_or(0);
                } else if k.eq_ignore_ascii_case("transfer-encoding")
                    && v.to_ascii_lowercase().contains("chunked")
                {
                    chunked = true;
                } else if k.eq_ignore_ascii_case("sec-websocket-key") {
                    ws_key = Some(v.to_owned());
                } else if k.eq_ignore_ascii_case("sec-websocket-protocol") {
                    ws_proto = v.split(',').next().map(|s| s.trim().to_owned());
                }
            }
        }
        if let Some(key) = ws_key {
            let accept = ws_accept(&key);
            let mut resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n"
            );
            if let Some(p) = ws_proto {
                resp.push_str(&format!("Sec-WebSocket-Protocol: {p}\r\n"));
            }
            resp.push_str("\r\n");
            if writer.write_all(resp.as_bytes()).is_err() {
                return;
            }
            serve_ws(&mut reader, &mut writer);
            return;
        }
        let mut received: usize = 0;
        let mut buf = [0u8; 64 * 1024];
        if chunked {
            loop {
                let mut sz_line = String::new();
                if reader.read_line(&mut sz_line).unwrap_or(0) == 0 {
                    return;
                }
                let Ok(mut sz) = usize::from_str_radix(sz_line.trim(), 16) else {
                    return;
                };
                if sz == 0 {
                    let mut crlf = String::new();
                    let _ = reader.read_line(&mut crlf);
                    break;
                }
                received += sz;
                while sz > 0 {
                    let want = sz.min(buf.len());
                    if reader.read_exact(&mut buf[..want]).is_err() {
                        return;
                    }
                    sz -= want;
                }
                let mut crlf = [0u8; 2];
                if reader.read_exact(&mut crlf).is_err() {
                    return;
                }
            }
        } else {
            let mut left = content_len;
            while left > 0 {
                let want = left.min(buf.len());
                if reader.read_exact(&mut buf[..want]).is_err() {
                    return;
                }
                received += want;
                left -= want;
            }
        }

        let res = match path {
            "/1b" => writer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx"),
            "/small" => {
                writer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nsmall-bytes")
            }
            "/slow300" => {
                std::thread::sleep(std::time::Duration::from_millis(300));
                writer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\ns")
            }
            "/headers320" => {
                let mut head = String::from("HTTP/1.1 200 OK\r\n");
                for i in 0..320 {
                    head.push_str(&format!("X-H-{i}: v{i}\r\n"));
                }
                head.push_str("Content-Length: 2\r\n\r\nok");
                writer.write_all(head.as_bytes())
            }
            "/1gb" => {
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {ONE_GIB}\r\n\r\n");
                if writer.write_all(head.as_bytes()).is_err() {
                    return;
                }
                let block = Arc::new(vec![b'D'; 256 * 1024]);
                for _ in 0..(ONE_GIB / block.len()) {
                    if writer.write_all(&block).is_err() {
                        return;
                    }
                }
                Ok(())
            }
            "/upload" => {
                let msg = format!("{received}");
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{msg}",
                    msg.len()
                );
                writer.write_all(resp.as_bytes())
            }
            _ => writer.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"),
        };
        if res.is_err() {
            break;
        }
    }
}

fn serve_ws(reader: &mut BufReader<TcpStream>, writer: &mut TcpStream) {
    let mut head = [0u8; 2];
    let mut payload = Vec::new();
    while reader.read_exact(&mut head).is_ok() {
        let opcode = head[0] & 0x0F;
        let masked = (head[1] & 0x80) != 0;
        let code = head[1] & 0x7F;
        let len: usize = if code < 126 {
            code as usize
        } else if code == 126 {
            let mut ext = [0u8; 2];
            if reader.read_exact(&mut ext).is_err() {
                break;
            }
            u16::from_be_bytes(ext) as usize
        } else {
            let mut ext = [0u8; 8];
            if reader.read_exact(&mut ext).is_err() {
                break;
            }
            u64::from_be_bytes(ext) as usize
        };
        let mut mask = [0u8; 4];
        if masked && reader.read_exact(&mut mask).is_err() {
            break;
        }
        payload.resize(len, 0);
        if len > 0 && reader.read_exact(&mut payload).is_err() {
            break;
        }
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        let reply_op = match opcode {
            0x8 => 0x8,
            0x9 => 0xA,
            other => other,
        };
        let mut frame = Vec::with_capacity(payload.len() + 10);
        frame.push(0x80 | reply_op);
        if payload.len() < 126 {
            frame.push(payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&payload);
        if writer.write_all(&frame).is_err() || opcode == 0x8 {
            break;
        }
    }
}

fn ws_accept(key: &str) -> String {
    let mut input = key.as_bytes().to_vec();
    input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let digest = sha1(&input);
    b64(&digest)
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let b0 = c[0] as u32;
        let b1 = if c.len() > 1 { c[1] as u32 } else { 0 };
        let b2 = if c.len() > 2 { c[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if c.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
