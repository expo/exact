//! Single-thread multiplexed RFC 6455 WebSocket pool (`poll` / `WSAPoll` + `rustls` platform
//! verifier) shared by Linux and Windows desktop hosts (LLP 1279 step 5b, P12).
//!
//! Each opened library owns one dedicated event-loop thread capable of holding hundreds or
//! thousands of simultaneous WebSockets with tiny memory overhead, system TLS trust (or optional
//! test root CA), HTTP `CONNECT` system proxy support, full RFC 6455 control (custom headers,
//! subprotocols, text/binary/ping/pong, close codes & reasons), and true TCP backpressure
//! (pauses `POLLIN` whenever caller read credits reach zero).

use exact_service_sockets::{
    rfc6455::{self, DecodedFrame, FrameDecoder, OP_BINARY, OP_CLOSE, OP_PING, OP_PONG, OP_TEXT},
    AsyncWebSocketClient, OnWsEvent, SocketOpenRequest, WsEvent, WsFrame, WsMessageKind,
};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::{
    pki_types::{CertificateDer, ServerName},
    ClientConfig, ClientConnection, RootCertStore,
};
use rustls_platform_verifier::BuilderVerifierExt;
use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
};
use url::Url;

#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(windows)]
use std::os::windows::io::AsRawSocket;

enum Cmd {
    Connect {
        id: u64,
        req: SocketOpenRequest,
        on_event: OnWsEvent,
    },
    Connected {
        id: u64,
        result: Result<ConnectedSock, String>,
    },
    Send {
        id: u64,
        seq: u64,
        frame: WsFrame,
    },
    Read {
        id: u64,
        credits: u32,
    },
    Close {
        id: u64,
        code: u16,
        reason: String,
    },
    DropSocket {
        id: u64,
    },
    Shutdown,
}

struct ConnectedSock {
    stream: TcpStream,
    host: String,
    secure: bool,
    handshake_req: Vec<u8>,
    expected_key: String,
    protocols: Vec<String>,
    /// Residual bytes read past HTTP `CONNECT` proxy 200 response headers, if any.
    prefetched: Vec<u8>,
}

struct OutChunk {
    bytes: Vec<u8>,
    offset: usize,
    seq: u64,
}

struct Conn {
    on_event: OnWsEvent,
    stream: Option<TcpStream>,
    tls: Option<ClientConnection>,
    ws_opened: bool,
    expected_key: String,
    protocols: Vec<String>,
    handshake_in: Vec<u8>,
    decoder: FrameDecoder,
    out_queue: VecDeque<OutChunk>,
    raw_out: Vec<u8>,
    raw_out_off: usize,
    credits: u32,
    close_sent: bool,
    terminated: bool,
}

/// Loopback TCP pair used to wake `poll`/`WSAPoll` immediately on both Unix and Windows.
struct Waker {
    tx: Mutex<TcpStream>,
    rx: TcpStream,
}

impl Waker {
    fn new() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let tx = TcpStream::connect(addr)?;
        let (rx, _) = listener.accept()?;
        tx.set_nonblocking(true)?;
        rx.set_nonblocking(true)?;
        let _ = tx.set_nodelay(true);
        Ok(Self {
            tx: Mutex::new(tx),
            rx,
        })
    }

    fn wake(&self) {
        if let Ok(mut tx) = self.tx.lock() {
            let _ = tx.write(&[1u8]);
        }
    }

    fn drain(&self) {
        let mut buf = [0u8; 64];
        loop {
            match (&self.rx).read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }
}

struct Shared {
    cmd_tx: Mutex<Option<mpsc::Sender<Cmd>>>,
    waker: Waker,
    closed: AtomicBool,
    tls_config: Arc<ClientConfig>,
    rng: SystemRandom,
    proxy_override: Option<String>,
}

/// One opened library's multiplexed desktop WebSocket pool.
pub struct DesktopWsClient {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// Opens a desktop WebSocket pool using the host OS's system TLS trust store and proxy settings.
pub fn open_ws_client() -> Result<Arc<dyn AsyncWebSocketClient>, String> {
    open_ws_with_options(None, None).map(|c| c as Arc<dyn AsyncWebSocketClient>)
}

/// Opens a desktop WebSocket pool with optional exclusive test root CA DER and proxy override.
pub fn open_ws_with_options(
    ca_der: Option<&[u8]>,
    proxy_override: Option<String>,
) -> Result<Arc<DesktopWsClient>, String> {
    let tls_config = build_tls_config(ca_der)?;
    let waker = Waker::new().map_err(|e| format!("cannot create WebSocket waker: {e}"))?;
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let shared = Arc::new(Shared {
        cmd_tx: Mutex::new(Some(cmd_tx)),
        waker,
        closed: AtomicBool::new(false),
        tls_config,
        rng: SystemRandom::new(),
        proxy_override,
    });
    let loop_shared = shared.clone();
    let worker = thread::Builder::new()
        .name("exact-ws-pool".into())
        .spawn(move || run_event_loop(loop_shared, cmd_rx))
        .map_err(|e| format!("cannot spawn WebSocket pool thread: {e}"))?;
    Ok(Arc::new(DesktopWsClient {
        shared,
        worker: Mutex::new(Some(worker)),
    }))
}

fn build_tls_config(ca_der: Option<&[u8]>) -> Result<Arc<ClientConfig>, String> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = if let Some(der) = ca_der {
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from(der.to_vec()))
            .map_err(|e| format!("invalid test CA DER: {e}"))?;
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| format!("TLS config failed: {e}"))?
            .with_root_certificates(roots)
            .with_no_client_auth()
    } else {
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .and_then(BuilderVerifierExt::with_platform_verifier)
            .map_err(|e| format!("system TLS verifier failed: {e}"))?
            .with_no_client_auth()
    };
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

impl DesktopWsClient {
    fn send_cmd(&self, cmd: Cmd) {
        if let Some(tx) = self
            .shared
            .cmd_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            if tx.send(cmd).is_ok() {
                self.shared.waker.wake();
            }
        }
    }
}

impl AsyncWebSocketClient for DesktopWsClient {
    fn connect(&self, id: u64, req: SocketOpenRequest, on_event: OnWsEvent) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        self.send_cmd(Cmd::Connect { id, req, on_event });
    }

    fn send(&self, id: u64, seq: u64, frame: WsFrame) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        self.send_cmd(Cmd::Send { id, seq, frame });
    }

    fn read(&self, id: u64, credits: u32) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        self.send_cmd(Cmd::Read { id, credits });
    }

    fn close(&self, id: u64, code: u16, reason: String) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        self.send_cmd(Cmd::Close { id, code, reason });
    }

    fn drop_socket(&self, id: u64) {
        self.send_cmd(Cmd::DropSocket { id });
    }
}

impl Drop for DesktopWsClient {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        self.send_cmd(Cmd::Shutdown);
        let _ = self
            .shared
            .cmd_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        self.shared.waker.wake();
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

fn random_bytes<const N: usize>(rng: &SystemRandom) -> [u8; N] {
    let mut out = [0u8; N];
    let _ = rng.fill(&mut out);
    out
}

fn run_event_loop(shared: Arc<Shared>, cmd_rx: mpsc::Receiver<Cmd>) {
    let mut conns: BTreeMap<u64, Conn> = BTreeMap::new();
    let mut read_buf = vec![0u8; 64 * 1024];

    loop {
        // Drain all pending commands before polling sockets.
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                Cmd::Shutdown => return,
                Cmd::Connect { id, req, on_event } => {
                    start_connect(&shared, &mut conns, id, req, on_event);
                }
                Cmd::Connected { id, result } => {
                    finish_connect(&shared, &mut conns, id, result);
                }
                Cmd::Send { id, seq, frame } => {
                    if let Some(conn) = conns.get_mut(&id) {
                        queue_ws_frame(&shared.rng, conn, seq, frame);
                        pump_write(conn);
                        if conn.terminated {
                            conns.remove(&id);
                        }
                    }
                }
                Cmd::Read { id, credits } => {
                    if let Some(conn) = conns.get_mut(&id) {
                        conn.credits = conn.credits.saturating_add(credits);
                        drain_frames(&shared.rng, conn);
                        if conn.terminated {
                            conns.remove(&id);
                        }
                    }
                }
                Cmd::Close { id, code, reason } => {
                    if let Some(conn) = conns.get_mut(&id) {
                        if !conn.close_sent && conn.ws_opened && !conn.terminated {
                            conn.close_sent = true;
                            let payload = if code == 0 {
                                Vec::new()
                            } else {
                                rfc6455::encode_close_payload(code, &reason)
                            };
                            let mask = random_bytes::<4>(&shared.rng);
                            let encoded = rfc6455::encode_client_frame(OP_CLOSE, &payload, mask);
                            queue_plain_bytes(conn, encoded, 0);
                            pump_write(conn);
                            if conn.terminated {
                                conns.remove(&id);
                            }
                        }
                    }
                }
                Cmd::DropSocket { id } => {
                    conns.remove(&id);
                }
            }
        }

        // Build poll set: [waker, active connected sockets...]
        let mut poll_ids: Vec<u64> = Vec::with_capacity(conns.len());
        let mut fds: Vec<PollFd> = Vec::with_capacity(conns.len() + 1);
        fds.push(PollFd::new_read(&shared.waker.rx));
        for (&id, conn) in &conns {
            let Some(stream) = &conn.stream else {
                continue;
            };
            let want_read = !conn.ws_opened
                || conn.tls.as_ref().is_some_and(|t| t.is_handshaking())
                || conn.credits > 0
                || conn.close_sent;
            let want_write = conn.raw_out_off < conn.raw_out.len()
                || !conn.out_queue.is_empty()
                || conn.tls.as_ref().is_some_and(|t| t.wants_write());
            let mut events: i16 = 0;
            if want_read {
                events |= POLLIN;
            }
            if want_write {
                events |= POLLOUT;
            }
            if events != 0 {
                poll_ids.push(id);
                fds.push(PollFd::new(stream, events));
            }
        }

        let rc = poll_fds(&mut fds, 250);
        if rc <= 0 {
            continue;
        }
        if (fds[0].revents & POLLIN) != 0 {
            shared.waker.drain();
        }

        let mut dead = Vec::new();
        for (idx, &id) in poll_ids.iter().enumerate() {
            let revents = fds[idx + 1].revents;
            if revents == 0 {
                continue;
            }
            let Some(conn) = conns.get_mut(&id) else {
                continue;
            };
            if (revents & POLLOUT) != 0 && !conn.terminated {
                pump_write(conn);
            }
            if (revents & (POLLIN | POLLHUP | POLLERR)) != 0 && !conn.terminated {
                pump_read(&shared.rng, conn, &mut read_buf);
            }
            if conn.terminated {
                dead.push(id);
            }
        }
        for id in dead {
            conns.remove(&id);
        }
    }
}

fn start_connect(
    shared: &Arc<Shared>,
    conns: &mut BTreeMap<u64, Conn>,
    id: u64,
    req: SocketOpenRequest,
    on_event: OnWsEvent,
) {
    let key = rfc6455::generate_key(random_bytes::<16>(&shared.rng));
    let handshake_req =
        match rfc6455::build_handshake_request(&req.url, &key, &req.headers, &req.protocols) {
            Ok(b) => b,
            Err(why) => {
                on_event(WsEvent::Failed(why));
                return;
            }
        };
    conns.insert(
        id,
        Conn {
            on_event,
            stream: None,
            tls: None,
            ws_opened: false,
            expected_key: key.clone(),
            protocols: req.protocols.clone(),
            handshake_in: Vec::new(),
            decoder: FrameDecoder::new(),
            out_queue: VecDeque::new(),
            raw_out: Vec::new(),
            raw_out_off: 0,
            credits: 0,
            close_sent: false,
            terminated: false,
        },
    );
    let shared_bg = shared.clone();
    let url = req.url;
    let protocols = req.protocols;
    let proxy_override = shared.proxy_override.clone();
    // Run DNS resolution + TCP connect (+ optional HTTP CONNECT proxy tunnel) off the event loop
    // so slow connects never stall other open WebSockets.
    let spawned = thread::Builder::new()
        .name("exact-ws-dial".into())
        .spawn(move || {
            let res = dial_tcp(
                &url,
                handshake_req,
                key,
                protocols,
                proxy_override.as_deref(),
            );
            if let Some(tx) = shared_bg
                .cmd_tx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
            {
                let _ = tx.send(Cmd::Connected { id, result: res });
                shared_bg.waker.wake();
            }
        });
    if let Err(e) = spawned {
        if let Some(mut conn) = conns.remove(&id) {
            fail_conn(
                &mut conn,
                format!("cannot start WebSocket connect thread: {e}"),
            );
        }
    }
}

fn dial_tcp(
    url: &str,
    handshake_req: Vec<u8>,
    expected_key: String,
    protocols: Vec<String>,
    proxy_override: Option<&str>,
) -> Result<ConnectedSock, String> {
    let parsed = Url::parse(url).map_err(|e| format!("bad WebSocket URL: {e}"))?;
    let secure = parsed.scheme().eq_ignore_ascii_case("wss");
    let host = parsed
        .host_str()
        .ok_or_else(|| "WebSocket URL has no host".to_owned())?
        .trim_matches(['[', ']'])
        .to_owned();
    let port = parsed.port().unwrap_or(if secure { 443 } else { 80 });

    let (stream, prefetched) =
        if let Some(proxy_addr) = resolve_ws_proxy(&host, secure, proxy_override) {
            dial_via_http_connect(&proxy_addr, &host, port)?
        } else {
            let addrs: Vec<SocketAddr> = (host.as_str(), port)
                .to_socket_addrs()
                .map_err(|e| format!("DNS resolution failed for {host}: {e}"))?
                .collect();
            let mut last_err = "no addresses resolved".to_owned();
            let mut connected = None;
            for addr in addrs {
                match TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(15)) {
                    Ok(s) => {
                        connected = Some(s);
                        break;
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
            (
                connected.ok_or_else(|| format!("WebSocket connect failed: {last_err}"))?,
                Vec::new(),
            )
        };
    let _ = stream.set_nodelay(true);
    stream
        .set_nonblocking(true)
        .map_err(|e| format!("nonblocking socket failed: {e}"))?;
    Ok(ConnectedSock {
        stream,
        host,
        secure,
        handshake_req,
        expected_key,
        protocols,
        prefetched,
    })
}

fn resolve_ws_proxy(host: &str, secure: bool, proxy_override: Option<&str>) -> Option<String> {
    if let Some(p) = proxy_override {
        return Some(p.to_owned());
    }
    if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1" {
        return None;
    }
    let vars: &[&str] = if secure {
        &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
    } else {
        &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    for var in vars {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn dial_via_http_connect(
    proxy: &str,
    host: &str,
    port: u16,
) -> Result<(TcpStream, Vec<u8>), String> {
    let normalized = if proxy.contains("://") {
        proxy.to_owned()
    } else {
        format!("http://{proxy}")
    };
    let parsed = Url::parse(&normalized).map_err(|e| format!("bad proxy URL: {e}"))?;
    let p_host = parsed.host_str().ok_or("proxy has no host")?;
    let p_port = parsed.port().unwrap_or(8080);
    let mut stream =
        TcpStream::connect((p_host, p_port)).map_err(|e| format!("proxy connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(15)));
    let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("proxy CONNECT write failed: {e}"))?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream
            .read(&mut tmp)
            .map_err(|e| format!("proxy CONNECT read failed: {e}"))?;
        if n == 0 {
            return Err("proxy closed connection during CONNECT".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let status_line = std::str::from_utf8(&buf[..end])
                .unwrap_or("")
                .lines()
                .next()
                .unwrap_or("");
            if !status_line.contains(" 200") {
                return Err(format!("proxy CONNECT rejected: {status_line}"));
            }
            let leftover = buf[end + 4..].to_vec();
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(None);
            return Ok((stream, leftover));
        }
        if buf.len() > 16384 {
            return Err("proxy CONNECT response too large".into());
        }
    }
}

fn finish_connect(
    shared: &Arc<Shared>,
    conns: &mut BTreeMap<u64, Conn>,
    id: u64,
    result: Result<ConnectedSock, String>,
) {
    let Some(conn) = conns.get_mut(&id) else {
        return;
    };
    let sock = match result {
        Ok(s) => s,
        Err(why) => {
            fail_conn(conn, why);
            conns.remove(&id);
            return;
        }
    };
    if sock.secure {
        let server_name = match ServerName::try_from(sock.host.clone()) {
            Ok(n) => n,
            Err(_) => {
                fail_conn(conn, format!("invalid TLS server name: {}", sock.host));
                conns.remove(&id);
                return;
            }
        };
        let tls = match ClientConnection::new(shared.tls_config.clone(), server_name) {
            Ok(c) => c,
            Err(e) => {
                fail_conn(conn, format!("TLS setup failed: {e}"));
                conns.remove(&id);
                return;
            }
        };
        conn.tls = Some(tls);
    }
    conn.stream = Some(sock.stream);
    conn.expected_key = sock.expected_key;
    conn.protocols = sock.protocols;
    queue_plain_bytes(conn, sock.handshake_req, 0);
    if !sock.prefetched.is_empty() {
        if let Some(tls) = &mut conn.tls {
            let mut cursor = io::Cursor::new(&sock.prefetched);
            let _ = tls.read_tls(&mut cursor);
        } else {
            conn.handshake_in.extend_from_slice(&sock.prefetched);
        }
    }
    pump_write(conn);
    if conn.terminated {
        conns.remove(&id);
    }
}

fn queue_ws_frame(rng: &SystemRandom, conn: &mut Conn, seq: u64, frame: WsFrame) {
    if conn.terminated || !conn.ws_opened || conn.close_sent {
        (conn.on_event)(WsEvent::Sent {
            seq,
            ok: false,
            reason: "socket is not open".into(),
        });
        return;
    }
    let opcode = match frame.kind {
        WsMessageKind::Text => OP_TEXT,
        WsMessageKind::Binary => OP_BINARY,
        WsMessageKind::Ping => OP_PING,
        WsMessageKind::Pong => OP_PONG,
    };
    let mask = random_bytes::<4>(rng);
    let encoded = rfc6455::encode_client_frame(opcode, &frame.payload, mask);
    queue_plain_bytes(conn, encoded, seq);
}

fn queue_plain_bytes(conn: &mut Conn, bytes: Vec<u8>, seq: u64) {
    conn.out_queue.push_back(OutChunk {
        bytes,
        offset: 0,
        seq,
    });
}

fn pump_write(conn: &mut Conn) {
    let Some(stream) = &mut conn.stream else {
        return;
    };
    if let Some(tls) = &mut conn.tls {
        // Seal plaintext into TLS records while keeping track of sent seq acknowledgments.
        let mut acked = Vec::new();
        while let Some(front) = conn.out_queue.front_mut() {
            let slice = &front.bytes[front.offset..];
            match tls.writer().write(slice) {
                Ok(n) if n > 0 => {
                    front.offset += n;
                    if front.offset >= front.bytes.len() {
                        let done = conn.out_queue.pop_front().unwrap();
                        if done.seq != 0 {
                            acked.push(done.seq);
                        }
                    }
                }
                _ => break,
            }
        }
        while tls.wants_write() {
            if tls.write_tls(&mut conn.raw_out).is_err() {
                fail_conn(conn, "TLS write failed".into());
                return;
            }
        }
        while conn.raw_out_off < conn.raw_out.len() {
            match stream.write(&conn.raw_out[conn.raw_out_off..]) {
                Ok(0) => {
                    fail_conn(conn, "socket closed during write".into());
                    return;
                }
                Ok(n) => conn.raw_out_off += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => {
                    fail_conn(conn, format!("WebSocket write failed: {e}"));
                    return;
                }
            }
        }
        if conn.raw_out_off >= conn.raw_out.len() {
            conn.raw_out.clear();
            conn.raw_out_off = 0;
        }
        for seq in acked {
            (conn.on_event)(WsEvent::Sent {
                seq,
                ok: true,
                reason: String::new(),
            });
        }
    } else {
        while let Some(front) = conn.out_queue.front_mut() {
            match stream.write(&front.bytes[front.offset..]) {
                Ok(0) => {
                    fail_conn(conn, "socket closed during write".into());
                    return;
                }
                Ok(n) => {
                    front.offset += n;
                    if front.offset >= front.bytes.len() {
                        let done = conn.out_queue.pop_front().unwrap();
                        if done.seq != 0 {
                            (conn.on_event)(WsEvent::Sent {
                                seq: done.seq,
                                ok: true,
                                reason: String::new(),
                            });
                        }
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => {
                    fail_conn(conn, format!("WebSocket write failed: {e}"));
                    return;
                }
            }
        }
    }
}

fn pump_read(rng: &SystemRandom, conn: &mut Conn, read_buf: &mut [u8]) {
    let mut eof = false;
    let mut plaintext = Vec::new();
    {
        let Some(stream) = &mut conn.stream else {
            return;
        };
        if let Some(tls) = &mut conn.tls {
            loop {
                match tls.read_tls(stream) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Ok(_) => {
                        if let Err(e) = tls.process_new_packets() {
                            fail_conn(conn, format!("TLS error: {e}"));
                            return;
                        }
                        loop {
                            match tls.reader().read(read_buf) {
                                Ok(0) => break,
                                Ok(n) => plaintext.extend_from_slice(&read_buf[..n]),
                                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                                Err(e) => {
                                    fail_conn(conn, format!("TLS read error: {e}"));
                                    return;
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => {
                        fail_conn(conn, format!("socket read error: {e}"));
                        return;
                    }
                }
            }
        } else {
            loop {
                match stream.read(read_buf) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Ok(n) => {
                        plaintext.extend_from_slice(&read_buf[..n]);
                        // Respect backpressure: stop reading more from TCP once we have data to
                        // satisfy the current credits (or handshake).
                        if conn.ws_opened && plaintext.len() >= 64 * 1024 {
                            break;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => {
                        fail_conn(conn, format!("socket read error: {e}"));
                        return;
                    }
                }
            }
        }
    }
    if conn.tls.as_ref().is_some_and(|t| t.wants_write()) {
        pump_write(conn);
        if conn.terminated {
            return;
        }
    }

    if !plaintext.is_empty() {
        if !conn.ws_opened {
            conn.handshake_in.extend_from_slice(&plaintext);
            match rfc6455::parse_handshake_response(
                &conn.handshake_in,
                &conn.expected_key,
                &conn.protocols,
            ) {
                Ok(Some((consumed, opened))) => {
                    let leftover = conn.handshake_in.split_off(consumed);
                    conn.handshake_in.clear();
                    conn.ws_opened = true;
                    (conn.on_event)(WsEvent::Opened(opened));
                    if !leftover.is_empty() {
                        conn.decoder.push(&leftover);
                    }
                }
                Ok(None) => {}
                Err(why) => {
                    fail_conn(conn, why);
                    return;
                }
            }
        } else {
            conn.decoder.push(&plaintext);
        }
    }

    if conn.ws_opened && !conn.terminated {
        drain_frames(rng, conn);
    }

    if eof && !conn.terminated {
        conn.terminated = true;
        if conn.ws_opened {
            (conn.on_event)(WsEvent::Closed {
                code: 1006,
                reason: String::new(),
                clean: false,
            });
        } else {
            (conn.on_event)(WsEvent::Failed(
                "WebSocket closed before handshake completed".into(),
            ));
        }
    }
}

fn drain_frames(rng: &SystemRandom, conn: &mut Conn) {
    while !conn.terminated {
        // Gate data message decoding on credits while still processing control frames if already
        // buffered or closing.
        if conn.credits == 0 && !conn.close_sent {
            break;
        }
        match conn.decoder.next_event() {
            Ok(Some(DecodedFrame::Text(t))) => {
                conn.credits = conn.credits.saturating_sub(1);
                (conn.on_event)(WsEvent::Message(WsFrame {
                    kind: WsMessageKind::Text,
                    payload: t.into_bytes(),
                }));
            }
            Ok(Some(DecodedFrame::Binary(b))) => {
                conn.credits = conn.credits.saturating_sub(1);
                (conn.on_event)(WsEvent::Message(WsFrame {
                    kind: WsMessageKind::Binary,
                    payload: b,
                }));
            }
            Ok(Some(DecodedFrame::Ping(p))) => {
                let mask = random_bytes::<4>(rng);
                queue_plain_bytes(conn, rfc6455::encode_client_frame(OP_PONG, &p, mask), 0);
                pump_write(conn);
            }
            Ok(Some(DecodedFrame::Pong(p))) => {
                conn.credits = conn.credits.saturating_sub(1);
                (conn.on_event)(WsEvent::Message(WsFrame {
                    kind: WsMessageKind::Pong,
                    payload: p,
                }));
            }
            Ok(Some(DecodedFrame::Close { code, reason })) => {
                if !conn.close_sent {
                    conn.close_sent = true;
                    let payload = rfc6455::encode_close_payload(code, &reason);
                    let mask = random_bytes::<4>(rng);
                    queue_plain_bytes(
                        conn,
                        rfc6455::encode_client_frame(OP_CLOSE, &payload, mask),
                        0,
                    );
                    pump_write(conn);
                }
                conn.terminated = true;
                (conn.on_event)(WsEvent::Closed {
                    code,
                    reason,
                    clean: true,
                });
                return;
            }
            Ok(None) => break,
            Err((_, why)) => {
                fail_conn(conn, why);
                return;
            }
        }
    }
}

fn fail_conn(conn: &mut Conn, why: String) {
    if conn.terminated {
        return;
    }
    conn.terminated = true;
    while let Some(pending) = conn.out_queue.pop_front() {
        if pending.seq != 0 {
            (conn.on_event)(WsEvent::Sent {
                seq: pending.seq,
                ok: false,
                reason: why.clone(),
            });
        }
    }
    (conn.on_event)(WsEvent::Failed(why));
}

// Thin cross-platform `poll` (Unix) / `WSAPoll` (Windows) wrapper with zero extra dependencies.
#[cfg(unix)]
const POLLIN: i16 = 0x0001;
#[cfg(unix)]
const POLLOUT: i16 = 0x0004;
#[cfg(unix)]
const POLLERR: i16 = 0x0008;
#[cfg(unix)]
const POLLHUP: i16 = 0x0010;

#[cfg(windows)]
const POLLIN: i16 = 0x0100; // POLLRDNORM
#[cfg(windows)]
const POLLOUT: i16 = 0x0010; // POLLWRNORM
#[cfg(windows)]
const POLLERR: i16 = 0x0001;
#[cfg(windows)]
const POLLHUP: i16 = 0x0002;

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    #[cfg(unix)]
    fd: i32,
    #[cfg(windows)]
    fd: usize,
    events: i16,
    revents: i16,
}

impl PollFd {
    fn new_read(stream: &TcpStream) -> Self {
        Self::new(stream, POLLIN)
    }

    fn new(stream: &TcpStream, events: i16) -> Self {
        Self {
            #[cfg(unix)]
            fd: stream.as_raw_fd(),
            #[cfg(windows)]
            fd: stream.as_raw_socket() as usize,
            events,
            revents: 0,
        }
    }
}

#[cfg(unix)]
fn poll_fds(fds: &mut [PollFd], timeout_ms: i32) -> i32 {
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    }
    unsafe { poll(fds.as_mut_ptr(), fds.len(), timeout_ms) }
}

#[cfg(windows)]
fn poll_fds(fds: &mut [PollFd], timeout_ms: i32) -> i32 {
    #[link(name = "ws2_32")]
    unsafe extern "system" {
        fn WSAPoll(fd_array: *mut PollFd, fds: u32, timeout: i32) -> i32;
    }
    unsafe { WSAPoll(fds.as_mut_ptr(), fds.len() as u32, timeout_ms) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn accept_ws_server_handshake(stream: &mut TcpStream) -> (String, Vec<(String, String)>) {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut tmp).unwrap();
            assert!(n > 0);
            buf.extend_from_slice(&tmp[..n]);
        }
        let text = String::from_utf8_lossy(&buf);
        let mut key = String::new();
        let mut proto = None;
        let mut headers = Vec::new();
        for (i, line) in text.split("\r\n").enumerate() {
            if i == 0 || line.is_empty() {
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                let v = v.trim().to_owned();
                if k.eq_ignore_ascii_case("sec-websocket-key") {
                    key = v.clone();
                } else if k.eq_ignore_ascii_case("sec-websocket-protocol") {
                    proto = v.split(',').next().map(|s| s.trim().to_owned());
                }
                headers.push((k.trim().to_owned(), v));
            }
        }
        let accept = rfc6455::accept_key(&key);
        let mut resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n"
        );
        if let Some(p) = &proto {
            resp.push_str(&format!("Sec-WebSocket-Protocol: {p}\r\n"));
        }
        resp.push_str("\r\n");
        stream.write_all(resp.as_bytes()).unwrap();
        (proto.unwrap_or_default(), headers)
    }

    fn read_client_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).unwrap();
        let opcode = head[0] & 0x0F;
        let masked = (head[1] & 0x80) != 0;
        assert!(masked, "client frames must be masked");
        let len_code = head[1] & 0x7F;
        let len: usize = if len_code < 126 {
            len_code as usize
        } else if len_code == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).unwrap();
            u16::from_be_bytes(ext) as usize
        } else {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).unwrap();
            u64::from_be_bytes(ext) as usize
        };
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask).unwrap();
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).unwrap();
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
        (opcode, payload)
    }

    fn write_server_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
        let mut frame = Vec::with_capacity(payload.len() + 10);
        frame.push(0x80 | opcode);
        if payload.len() < 126 {
            frame.push(payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(payload);
        stream.write_all(&frame).unwrap();
    }

    #[test]
    fn desktop_ws_pool_verifies_headers_protocol_frames_backpressure_and_100_sockets() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_s = stop.clone();
        let server = thread::spawn(move || {
            let mut handles = Vec::new();
            while !stop_s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let stop_c = stop_s.clone();
                        handles.push(thread::spawn(move || {
                            let (_, headers) = accept_ws_server_handshake(&mut stream);
                            let is_multi = headers
                                .iter()
                                .any(|(k, v)| k.eq_ignore_ascii_case("x-mode") && v == "hold");
                            if is_multi {
                                write_server_frame(&mut stream, OP_TEXT, b"held");
                                while !stop_c.load(Ordering::Relaxed) {
                                    let _ =
                                        stream.set_read_timeout(Some(Duration::from_millis(50)));
                                    let mut b = [0u8; 1];
                                    match stream.read(&mut b) {
                                        Ok(0) => break,
                                        Err(e)
                                            if matches!(
                                                e.kind(),
                                                ErrorKind::WouldBlock | ErrorKind::TimedOut
                                            ) => {}
                                        _ => break,
                                    }
                                }
                                return;
                            }
                            let mut seen_custom = headers
                                .iter()
                                .any(|(k, v)| k.eq_ignore_ascii_case("x-auth") && v == "tok-42");
                            assert!(seen_custom);
                            seen_custom = true;
                            let _ = seen_custom;
                            loop {
                                let (op, payload) = read_client_frame(&mut stream);
                                match op {
                                    OP_TEXT => {
                                        // Echo text, then send an extra binary frame to test
                                        // credit gating.
                                        write_server_frame(&mut stream, OP_TEXT, &payload);
                                        write_server_frame(&mut stream, OP_BINARY, b"extra");
                                    }
                                    OP_PING => {
                                        write_server_frame(&mut stream, OP_PONG, &payload);
                                    }
                                    OP_CLOSE => {
                                        write_server_frame(&mut stream, OP_CLOSE, &payload);
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }));
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
            for h in handles {
                let _ = h.join();
            }
        });

        let client = open_ws_client().unwrap();

        // 1. Headers, subprotocol, text/binary/ping/pong, credit backpressure, close code/reason.
        let (tx, rx) = mpsc::channel();
        client.connect(
            1,
            SocketOpenRequest {
                url: format!("ws://127.0.0.1:{port}/chat"),
                origin: exact_service_http::Origin::new("ws", "127.0.0.1", port),
                headers: vec![("X-Auth".into(), "tok-42".into())],
                protocols: vec!["chat.v2".into(), "chat.v1".into()],
            },
            Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
        );
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WsEvent::Opened(o) => assert_eq!(o.protocol, "chat.v2"),
            other => panic!("expected Opened, got {other:?}"),
        }

        client.send(
            1,
            10,
            WsFrame {
                kind: WsMessageKind::Text,
                payload: b"hello".to_vec(),
            },
        );
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WsEvent::Sent {
                seq: 10, ok: true, ..
            } => {}
            other => panic!("expected Sent(10), got {other:?}"),
        }

        // With 0 credits, neither echoed frame is delivered yet!
        assert!(rx.recv_timeout(Duration::from_millis(120)).is_err());

        // Grant 1 credit -> exactly the text frame arrives, binary frame stays gated.
        client.read(1, 1);
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WsEvent::Message(f) => {
                assert_eq!(f.kind, WsMessageKind::Text);
                assert_eq!(f.payload, b"hello");
            }
            other => panic!("expected Text, got {other:?}"),
        }
        assert!(rx.recv_timeout(Duration::from_millis(120)).is_err());

        // Grant 1 more credit -> binary frame arrives.
        client.read(1, 1);
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WsEvent::Message(f) => {
                assert_eq!(f.kind, WsMessageKind::Binary);
                assert_eq!(f.payload, b"extra");
            }
            other => panic!("expected Binary, got {other:?}"),
        }

        // Ping -> Pong delivered with credit.
        client.read(1, 1);
        client.send(
            1,
            11,
            WsFrame {
                kind: WsMessageKind::Ping,
                payload: b"ping!".to_vec(),
            },
        );
        let mut saw_sent = false;
        let mut saw_pong = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !(saw_sent && saw_pong) {
            assert!(Instant::now() < deadline);
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                WsEvent::Sent {
                    seq: 11, ok: true, ..
                } => saw_sent = true,
                WsEvent::Message(f) if f.kind == WsMessageKind::Pong => {
                    assert_eq!(f.payload, b"ping!");
                    saw_pong = true;
                }
                other => panic!("unexpected during ping: {other:?}"),
            }
        }

        // Close with custom code & reason.
        client.close(1, 4002, "bye".into());
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WsEvent::Closed {
                code: 4002,
                reason,
                clean: true,
            } => assert_eq!(reason, "bye"),
            other => panic!("expected Closed(4002), got {other:?}"),
        }

        // 2. 100 simultaneous open sockets on the single event-loop thread.
        let (mtx, mrx) = mpsc::channel();
        for id in 100..200u64 {
            let mtx = mtx.clone();
            client.connect(
                id,
                SocketOpenRequest {
                    url: format!("ws://127.0.0.1:{port}/hold/{id}"),
                    origin: exact_service_http::Origin::new("ws", "127.0.0.1", port),
                    headers: vec![("X-Mode".into(), "hold".into())],
                    protocols: Vec::new(),
                },
                Arc::new(move |ev| {
                    if matches!(ev, WsEvent::Opened(_)) {
                        let _ = mtx.send(id);
                    }
                }),
            );
        }
        for _ in 0..100 {
            let _ = mrx.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        for id in 100..200u64 {
            client.drop_socket(id);
        }

        drop(client);
        stop.store(true, Ordering::Relaxed);
        server.join().unwrap();
    }
}
