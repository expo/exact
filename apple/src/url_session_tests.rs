//! The Swift sender, compiled from its source and driven through `send_hop` and the carrier.
#![cfg(target_os = "macos")]
use super::*;
use exact_grants::{HttpMethod, Origin};
use exact_js_ibex::capsec_carriers::{CarrierError, ExactHttpCarrier};
use std::ffi::{c_char, CString};
use std::net::Ipv6Addr;
use std::path::Path;
use std::sync::mpsc;

extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

const HEADER: &str = "#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n\
bool exact_http_sender_install(void *, void *(*)(const uint8_t *, size_t, const uint8_t *, size_t, const void *, bool (*)(const void *, uint8_t, uint16_t, const uint8_t *, size_t)), void (*)(void *));\n";

// Stores the callbacks the sender installs in the two words `worker` points to.
const HARNESS: &str = r#"import Foundation
@_cdecl("exact_http_sender_install")
public func capture(
  _ worker: UnsafeMutableRawPointer?,
  _ start: (@convention(c) (UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int, UnsafeRawPointer?, (@convention(c) (UnsafeRawPointer?, UInt8, UInt16, UnsafePointer<UInt8>?, Int) -> Bool)?) -> UnsafeMutableRawPointer?)?,
  _ close: (@convention(c) (UnsafeMutableRawPointer?) -> Void)?
) -> Bool {
  let words = worker!.assumingMemoryBound(to: UnsafeRawPointer?.self)
  words[0] = unsafeBitCast(start, to: UnsafeRawPointer?.self)
  words[1] = unsafeBitCast(close, to: UnsafeRawPointer?.self)
  return true
}
@_cdecl("exact_test_install_http")
public func installForTest(_ worker: UnsafeMutableRawPointer) -> Bool { installIbexHTTP(worker) }
"#;

fn sender() -> Sender {
    let dir = std::env::temp_dir().join(format!(
        "exact-http-sender-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let (header, harness) = (dir.join("Links.h"), dir.join("Harness.swift"));
    std::fs::write(&header, HEADER).unwrap();
    std::fs::write(&harness, HARNESS).unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let library = dir.join("http_sender.dylib");
    let out = std::process::Command::new("xcrun")
        .args([
            "swiftc",
            "-emit-library",
            "-parse-as-library",
            "-module-name",
            "HttpSenderCheck",
        ])
        .arg("-import-objc-header")
        .arg(&header)
        .arg("-module-cache-path")
        .arg(manifest.join("../target/swift-cache"))
        .arg("-o")
        .args([
            &library,
            &manifest.join("native-views/HttpSender.swift"),
            &harness,
        ])
        .output()
        .expect("xcrun swiftc runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut words = [std::ptr::null_mut::<c_void>(); 2];
    unsafe {
        let path = CString::new(library.to_str().unwrap()).unwrap();
        let handle = dlopen(path.as_ptr(), 2);
        assert!(!handle.is_null(), "the sender library loads");
        let install = dlsym(handle, c"exact_test_install_http".as_ptr());
        assert!(
            !install.is_null(),
            "the sender library exports its installer"
        );
        let install: unsafe extern "C" fn(*mut c_void) -> bool = std::mem::transmute(install);
        assert!(install(words.as_mut_ptr().cast()));
        assert!(
            words.iter().all(|w| !w.is_null()),
            "the sender installed both callbacks"
        );
        let sender = Sender {
            start: std::mem::transmute::<*mut c_void, Start>(words[0]),
            close: std::mem::transmute::<*mut c_void, Close>(words[1]),
        };
        let _ = std::fs::remove_dir_all(&dir);
        sender
    }
}

fn request(url: &str, host: &str, port: u16) -> HttpRequest {
    HttpRequest {
        url: url.into(),
        origin: Origin::new("http", host, port),
        method: HttpMethod::Get,
        headers: vec![],
        body: vec![],
    }
}

/// Answers each connection with the address it was accepted on and the Host it was sent.
fn answer_with_address(listener: TcpListener) {
    std::thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap_or(0) == 1 {
                head.push(byte[0]);
            }
            let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
            let host = text
                .lines()
                .find_map(|l| l.strip_prefix("host: "))
                .unwrap_or("");
            let body = format!("{} {host}", socket.local_addr().unwrap().ip());
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(reply.as_bytes());
        }
    });
}

// URLSession resolved the name itself, so both hops reached the first address it chose.
#[test]
fn each_hop_reaches_the_address_the_carrier_selected() {
    let v6 = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).unwrap();
    let port = v6.local_addr().unwrap().port();
    let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    answer_with_address(v6);
    answer_with_address(v4);
    let sender = sender();
    for host in ["localhost", "a.localhost"] {
        for ip in [
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::LOCALHOST),
        ] {
            let url = format!("http://{host}:{port}/");
            let mut response = sender.send_hop(&request(&url, host, port), ip).unwrap();
            let mut body = String::new();
            response.body.read_to_string(&mut body).unwrap();
            assert_eq!(body, format!("{ip} {host}:{port}"), "{url}");
        }
    }
}

// With the body delivered whole, the server wrote all of it before the carrier refused it.
#[test]
fn the_carrier_stops_a_response_past_its_headroom_while_the_server_sends() {
    const MIB: usize = 1 << 20;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (wrote, written) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut head = [0; 1024];
        let _ = socket.read(&mut head).unwrap();
        let length = 72 * MIB;
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
        let chunk = vec![b'x'; MIB];
        let mut sent = socket.write_all(head.as_bytes());
        for count in 0..length / MIB {
            if count == 65 {
                std::thread::sleep(Duration::from_millis(500));
            }
            sent = sent.and_then(|()| socket.write_all(&chunk));
        }
        wrote.send(sent.is_err()).unwrap();
    });
    let grants = format!("net.fetch http://127.0.0.1:{port}\nnet.fetch local-network development");
    let policy = exact_grants::policy::AppGrantPolicy {
        app: exact_grants::GrantSet::parse(&grants).unwrap(),
        ..exact_grants::policy::AppGrantPolicy::empty()
    };
    let session =
        exact_js_ibex::CapSecSession::new(Arc::new(policy.resolve(&Default::default()).unwrap()));
    let carrier = ExactHttpCarrier::new(session, Arc::new(sender()));
    let url = format!("http://127.0.0.1:{port}/large");
    let refused = carrier.fetch_simple("app", &url, "GET", vec![], 16 * MIB);
    assert!(
        matches!(refused, Err(CarrierError::HeapBudgetExceeded(_))),
        "{refused:?}"
    );
    assert!(
        written.recv().unwrap(),
        "the server finished writing the response"
    );
}
