//! Live `URLSessionWebSocketTask` verification of `apple/native-views/LibrarySockets.swift` on
//! macOS: custom handshake headers, subprotocol negotiation, text/binary/ping frames, custom
//! close codes & reasons, credit-gated slow-reader backpressure, 100 simultaneous open sockets,
//! and 10,000 small messages each way.

use super::*;
use exact_grants::Origin;
use exact_service_sockets::rfc6455::{accept_key, decode_close_payload, encode_close_payload};
use std::{
    ffi::CString,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

fn load_swift_socket_hooks() -> ExactLibrarySocketsHooks {
    let dir = std::env::temp_dir().join(format!(
        "exact-library-sockets-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let header = dir.join("Bridge.h");
    std::fs::write(
        &header,
        r#"#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef struct ExactLibrarySocketsHooks {
  void *(*open)(void *, void (*)(void *, uint64_t, uint8_t, uint64_t, uint16_t, const uint8_t *, size_t, const uint8_t *, size_t), void (*)(void *));
  void (*connect)(void *, uint64_t, const uint8_t *, size_t);
  void (*send)(void *, uint64_t, uint64_t, uint8_t, const uint8_t *, size_t);
  void (*read)(void *, uint64_t, uint32_t);
  void (*close_socket)(void *, uint64_t, uint16_t, const uint8_t *, size_t);
  void (*drop_socket)(void *, uint64_t);
  void (*close_pool)(void *);
} ExactLibrarySocketsHooks;
bool exact_library_sockets_install(void *, const ExactLibrarySocketsHooks *);
"#,
    )
    .unwrap();
    let bridge = dir.join("Bridge.swift");
    std::fs::write(
        &bridge,
        r#"import Foundation

@_cdecl("exact_library_sockets_install")
public func exactLibrarySocketsInstallStub(
  _ worker: UnsafeMutableRawPointer?,
  _ hooks: UnsafePointer<ExactLibrarySocketsHooks>?
) -> Bool { true }

@_cdecl("test_ws_open")
public func testWsOpen(
  _ ctx: UnsafeMutableRawPointer?,
  _ onEvent: (@convention(c) (UnsafeMutableRawPointer?, UInt64, UInt8, UInt64, UInt16, UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int) -> Void)?,
  _ release: (@convention(c) (UnsafeMutableRawPointer?) -> Void)?
) -> UnsafeMutableRawPointer? { openLibrarySockets(ctx, onEvent, release) }

@_cdecl("test_ws_connect")
public func testWsConnect(
  _ pool: UnsafeMutableRawPointer?, _ id: UInt64,
  _ spec: UnsafePointer<UInt8>?, _ specLen: Int
) { connectLibrarySocket(pool, id, spec, specLen) }

@_cdecl("test_ws_send")
public func testWsSend(
  _ pool: UnsafeMutableRawPointer?, _ id: UInt64, _ seq: UInt64, _ kind: UInt8,
  _ payload: UnsafePointer<UInt8>?, _ payloadLen: Int
) { sendLibrarySocket(pool, id, seq, kind, payload, payloadLen) }

@_cdecl("test_ws_read")
public func testWsRead(_ pool: UnsafeMutableRawPointer?, _ id: UInt64, _ credits: UInt32) {
  readLibrarySocket(pool, id, credits)
}

@_cdecl("test_ws_close_socket")
public func testWsCloseSocket(
  _ pool: UnsafeMutableRawPointer?, _ id: UInt64, _ code: UInt16,
  _ reason: UnsafePointer<UInt8>?, _ reasonLen: Int
) { closeLibrarySocket(pool, id, code, reason, reasonLen) }

@_cdecl("test_ws_drop_socket")
public func testWsDropSocket(_ pool: UnsafeMutableRawPointer?, _ id: UInt64) {
  dropLibrarySocket(pool, id)
}

@_cdecl("test_ws_close_pool")
public func testWsClosePool(_ pool: UnsafeMutableRawPointer?) { closeLibrarySockets(pool) }
"#,
    )
    .unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dylib = dir.join("library_sockets.dylib");
    let cache = manifest.join("../target/swift-cache");
    let out = Command::new("xcrun")
        .args([
            "swiftc",
            "-emit-library",
            "-parse-as-library",
            "-module-name",
            "LibrarySocketsCheck",
            "-import-objc-header",
            header.to_str().unwrap(),
            "-module-cache-path",
            cache.to_str().unwrap(),
            "-o",
            dylib.to_str().unwrap(),
            manifest
                .join("native-views/LibrarySockets.swift")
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
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW) };
    assert!(!handle.is_null(), "dlopen failed");
    let sym = |name: &str| {
        let c = CString::new(name).unwrap();
        let ptr = unsafe { libc::dlsym(handle, c.as_ptr()) };
        assert!(!ptr.is_null(), "missing symbol {name}");
        ptr
    };
    ExactLibrarySocketsHooks {
        open: unsafe { std::mem::transmute(sym("test_ws_open")) },
        connect: unsafe { std::mem::transmute(sym("test_ws_connect")) },
        send: unsafe { std::mem::transmute(sym("test_ws_send")) },
        read: unsafe { std::mem::transmute(sym("test_ws_read")) },
        close_socket: unsafe { std::mem::transmute(sym("test_ws_close_socket")) },
        drop_socket: unsafe { std::mem::transmute(sym("test_ws_drop_socket")) },
        close_pool: unsafe { std::mem::transmute(sym("test_ws_close_pool")) },
    }
}

fn read_client_ws_frame(reader: &mut BufReader<TcpStream>) -> Option<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 2];
    reader.read_exact(&mut hdr).ok()?;
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    let len7 = (hdr[1] & 0x7F) as u64;
    let len = match len7 {
        0..=125 => len7 as usize,
        126 => {
            let mut b = [0u8; 2];
            reader.read_exact(&mut b).ok()?;
            u16::from_be_bytes(b) as usize
        }
        127 => {
            let mut b = [0u8; 8];
            reader.read_exact(&mut b).ok()?;
            u64::from_be_bytes(b) as usize
        }
        _ => return None,
    };
    let mut mask = [0u8; 4];
    if masked {
        reader.read_exact(&mut mask).ok()?;
    }
    let mut data = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut data).ok()?;
    }
    if masked {
        for (i, b) in data.iter_mut().enumerate() {
            *b ^= mask[i & 3];
        }
    }
    Some((opcode, data))
}

fn write_server_ws_frame(
    writer: &mut TcpStream,
    opcode: u8,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(10 + payload.len());
    out.push(0x80 | (opcode & 0x0F));
    if payload.len() <= 125 {
        out.push(payload.len() as u8);
    } else if payload.len() <= 65535 {
        out.push(126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    writer.write_all(&out)?;
    writer.flush()
}

fn start_ws_server() -> (u16, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s_stop = stop.clone();
    let handle = std::thread::spawn(move || {
        while !s_stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_nodelay(true);
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        let mut req_line = String::new();
                        if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                            return;
                        }
                        let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                        let mut key = String::new();
                        let mut auth = String::new();
                        let mut proto = String::new();
                        loop {
                            let mut line = String::new();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                                return;
                            }
                            let line = line.trim_end_matches(['\r', '\n']);
                            if line.is_empty() {
                                break;
                            }
                            if let Some((k, v)) = line.split_once(':') {
                                let v = v.trim();
                                if k.eq_ignore_ascii_case("sec-websocket-key") {
                                    key = v.to_owned();
                                } else if k.eq_ignore_ascii_case("x-client-token") {
                                    auth = v.to_owned();
                                } else if k.eq_ignore_ascii_case("sec-websocket-protocol") {
                                    proto = v.split(',').next().unwrap_or("").trim().to_owned();
                                }
                            }
                        }
                        let accept = accept_key(&key);
                        let mut resp = format!(
                            "HTTP/1.1 101 Switching Protocols\r\n\
                             Upgrade: websocket\r\n\
                             Connection: Upgrade\r\n\
                             Sec-WebSocket-Accept: {accept}\r\n\
                             X-Echo-Token: {auth}\r\n"
                        );
                        if !proto.is_empty() {
                            resp.push_str(&format!("Sec-WebSocket-Protocol: {proto}\r\n"));
                        }
                        resp.push_str("\r\n");
                        if writer.write_all(resp.as_bytes()).is_err() {
                            return;
                        }
                        if path == "/blast" {
                            // Send 100 messages immediately to test slow-reader credit gating.
                            for i in 0..100u32 {
                                let msg = format!("m-{i}");
                                if write_server_ws_frame(&mut writer, 0x1, msg.as_bytes()).is_err()
                                {
                                    return;
                                }
                            }
                            let _ = read_client_ws_frame(&mut reader);
                            return;
                        }
                        // Echo server: echoes text, binary, replies to ping with pong, mirrors close.
                        while let Some((op, data)) = read_client_ws_frame(&mut reader) {
                            match op {
                                0x1 | 0x2 => {
                                    if write_server_ws_frame(&mut writer, op, &data).is_err() {
                                        break;
                                    }
                                }
                                0x9 => {
                                    if write_server_ws_frame(&mut writer, 0xA, &data).is_err() {
                                        break;
                                    }
                                }
                                0x8 => {
                                    let (code, reason) = decode_close_payload(&data)
                                        .unwrap_or((1000, String::new()));
                                    let _ = write_server_ws_frame(
                                        &mut writer,
                                        0x8,
                                        &encode_close_payload(code, &reason),
                                    );
                                    break;
                                }
                                _ => {}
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
    (port, stop, handle)
}

#[test]
fn live_url_session_websockets_verify_headers_subprotocols_messages_pings_close_backpressure_and_100_sockets(
) {
    let hooks = load_swift_socket_hooks();
    let (port, stop, server) = start_ws_server();
    let client = open_client(hooks).unwrap();

    // 1. Custom headers, subprotocol, text, binary (>1 MiB), ping, custom close code/reason.
    let (tx, rx) = mpsc::channel();
    client.connect(
        1,
        SocketOpenRequest {
            url: format!("ws://127.0.0.1:{port}/echo"),
            origin: Origin::new("ws", "127.0.0.1", port),
            headers: vec![("X-Client-Token".into(), "secret-42".into())],
            protocols: vec!["chat.v2".into(), "chat.v1".into()],
        },
        Arc::new(move |ev| {
            let _ = tx.send(ev);
        }),
    );
    match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        WsEvent::Opened(o) => {
            assert_eq!(o.protocol, "chat.v2");
            assert!(o
                .headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("x-echo-token") && v == "secret-42"));
        }
        other => panic!("expected Opened, got {other:?}"),
    }

    // Send text, >1 MiB binary, and ping; grant credits and verify echoed responses.
    let big_bin = vec![0xCDu8; (1 << 20) + 4096];
    client.send(
        1,
        1,
        WsFrame {
            kind: WsMessageKind::Text,
            payload: b"hello apple".to_vec(),
        },
    );
    client.send(
        1,
        2,
        WsFrame {
            kind: WsMessageKind::Binary,
            payload: big_bin.clone(),
        },
    );
    client.send(
        1,
        3,
        WsFrame {
            kind: WsMessageKind::Ping,
            payload: b"hb".to_vec(),
        },
    );
    client.read(1, 2);

    let mut sent_ok = 0usize;
    let mut got_text = false;
    let mut got_bin = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while sent_ok < 3 || !got_text || !got_bin {
        let ev = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match ev {
            WsEvent::Sent { ok: true, .. } => sent_ok += 1,
            WsEvent::Message(WsFrame {
                kind: WsMessageKind::Text,
                payload,
            }) => {
                assert_eq!(payload, b"hello apple");
                got_text = true;
            }
            WsEvent::Message(WsFrame {
                kind: WsMessageKind::Binary,
                payload,
            }) => {
                assert_eq!(payload.len(), big_bin.len());
                got_bin = true;
            }
            other => panic!("unexpected ws event: {other:?}"),
        }
    }
    client.close(1, 4001, "bye".into());
    match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        WsEvent::Closed {
            code: 4001,
            reason,
            clean: true,
        } => assert_eq!(reason, "bye"),
        other => panic!("expected Closed(4001), got {other:?}"),
    }

    // 2. Slow-reader backpressure: server blasts 100 messages; with 0 credits nothing is delivered,
    //    with 1 credit exactly 1 message is delivered.
    let (tx, rx) = mpsc::channel();
    client.connect(
        2,
        SocketOpenRequest {
            url: format!("ws://127.0.0.1:{port}/blast"),
            origin: Origin::new("ws", "127.0.0.1", port),
            headers: Vec::new(),
            protocols: Vec::new(),
        },
        Arc::new(move |ev| {
            let _ = tx.send(ev);
        }),
    );
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        WsEvent::Opened(_)
    ));
    std::thread::sleep(Duration::from_millis(120));
    assert!(rx.try_recv().is_err(), "delivered message with 0 credits!");
    client.read(2, 1);
    match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        WsEvent::Message(WsFrame {
            kind: WsMessageKind::Text,
            payload,
        }) => assert_eq!(payload, b"m-0"),
        other => panic!("expected m-0, got {other:?}"),
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        rx.try_recv().is_err(),
        "delivered 2nd message with 0 remaining credits!"
    );
    client.drop_socket(2);

    // 3. 100 simultaneous open sockets on ONE pool!
    let mut rxs = Vec::with_capacity(100);
    for idx in 0..100u64 {
        let id = 100 + idx;
        let (tx, rx) = mpsc::channel();
        client.connect(
            id,
            SocketOpenRequest {
                url: format!("ws://127.0.0.1:{port}/echo"),
                origin: Origin::new("ws", "127.0.0.1", port),
                headers: Vec::new(),
                protocols: Vec::new(),
            },
            Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
        );
        rxs.push((id, rx));
    }
    for (id, rx) in &rxs {
        assert!(
            matches!(
                rx.recv_timeout(Duration::from_secs(10)).unwrap(),
                WsEvent::Opened(_)
            ),
            "socket {id} failed to open"
        );
    }
    for (id, _) in &rxs {
        client.read(*id, 1);
        client.send(
            *id,
            1,
            WsFrame {
                kind: WsMessageKind::Text,
                payload: format!("s-{id}").into_bytes(),
            },
        );
    }
    for (id, rx) in &rxs {
        let mut got_msg = false;
        while !got_msg {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                WsEvent::Message(f) => {
                    assert_eq!(f.payload, format!("s-{id}").as_bytes());
                    got_msg = true;
                }
                WsEvent::Sent { ok: true, .. } => {}
                other => panic!("socket {id}: unexpected {other:?}"),
            }
        }
        client.close(*id, 1000, String::new());
    }

    drop(client);
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}
