//! iOS apps that follow a declared stream (LLP 1016.000 D9, D10).
#![cfg(target_os = "macos")]

#[path = "support/socket.rs"]
mod socket;

use exact_apple_tool::{build, simulator::simctl, simulator::Simulator};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

/// Without a button or a timer, an app takes the archive that otherwise only sends requests.
/// The event closes the gate, so a client that leaves has read it.
#[test]
#[ignore = "builds an iOS app and requires a simulator"]
fn an_app_with_a_stream_and_no_input_reads_its_events() -> exact_apple_tool::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let app = tempfile::tempdir().unwrap();
    let source = app.path().join("app.contract");
    std::fs::write(
        app.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.live","name":"Live"},
            "event_streams":{"event":{"on_event":"record","idle_ms":3600000}}}"#,
    )
    .unwrap();
    std::fs::write(
        &source,
        format!(
            r#"source events() -> string:
  url "http://{}/events"
component App:
  state live = true
  resource event = events() when live as shape string else empty()
  action record:
    live = event != "stop"
  view:
    text event
"#,
            listener.local_addr().unwrap()
        ),
    )
    .unwrap();
    let options = build::Options {
        simulator: true,
        development: false,
        reference: false,
    };
    let product = build::build_app_core_from(options, "live", &source)?;
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: \"go\"\n\n",
            )
            .unwrap();
        // The first event leaves the connection open.
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        assert!(stream.read(&mut [0]).is_err());
        stream.write_all(b"data: \"stop\"\n\n").unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
    });
    let mut device = Simulator::fresh_named("event-streams")?;
    device.install(&product)?;
    let pid = device.start(&product, &[])?;
    server.join().unwrap();
    device.stop(pid)?;
    device.delete()
}

const FEED: &str = r#"source book() -> number:
  url "ws://ADDRESS/feed"
source tell(price: number, ends: number) -> bool:
  socket book
  body json
component App:
  state ends = 0
  state down = false
  resource last = book() as shape number?
  mutation told as shape bool queue
  action opened:
    send told = tell(0, ends)
  action record:
    send told = tell(last ?? 0, ends)
  action closed:
    ends = ends + 1
    down = true
  action again:
    down = false
    refresh last
  task retry when down:
    after(200, again)
  view:
    text "{last ?? 0}"
"#;

/// The app tells the server of each connection and price, and of the ends that it saw.
/// The server answers pings throughout, so only a suspended app can lose its connection.
#[test]
#[ignore = "builds an iOS app and requires a simulator"]
fn a_suspended_app_ends_its_socket_once_on_return() -> exact_apple_tool::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let app = tempfile::tempdir().unwrap();
    let source = app.path().join("app.contract");
    let address = listener.local_addr().unwrap().to_string();
    std::fs::write(&source, FEED.replace("ADDRESS", &address)).unwrap();
    let manifest = r#"{"app":{"id":"dev.exact.feed","name":"Feed"},
        "grants":["net.websocket ws://ADDRESS"],
        "event_streams":{"last":{"on_open":"opened","on_event":"record","on_end":"closed","idle_ms":4000}}}"#;
    let manifest = manifest.replace("ADDRESS", &address);
    std::fs::write(app.path().join("app.json"), manifest).unwrap();
    let options = build::Options {
        simulator: true,
        development: true,
        reference: false,
    };
    let product = build::build_app_core_from(options, "feed", &source)?;

    let (heard, hears) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (at, stream) in listener.incoming().flatten().enumerate() {
            let heard = heard.clone();
            std::thread::spawn(move || follow(stream, |text| heard.send((at, text)).unwrap()));
        }
    });
    let next = |seconds| hears.recv_timeout(Duration::from_secs(seconds));
    let told = |at, price, ends| Ok((at, format!(r#"{{"ends":{ends},"price":{price}}}"#)));

    let mut device = Simulator::fresh_named("d2a-socket-apple")?;
    device.install(&product)?;
    let pid = device.start(&product, &[])?;
    for price in [0, 10, 11] {
        assert_eq!(next(60), told(0, price, 0));
    }
    // Three idle times pass without a message.
    assert!(next(12).is_err());
    simctl(&["launch", &device.id, "com.apple.Preferences"])?;
    assert!(next(20).is_err());
    simctl(&["launch", &device.id, &product.identifier])?;
    for price in [0, 10, 11] {
        assert_eq!(next(20), told(1, price, 1));
    }
    assert!(next(6).is_err());
    device.stop(pid)?;
    device.delete()
}

/// Send two prices after the first message, report each message and answer each ping.
fn follow(mut stream: std::net::TcpStream, heard: impl Fn(String)) {
    let request = socket::Request::read(&mut stream).unwrap();
    request.accept(&mut stream, "").unwrap();
    let mut prices = ["10", "11"].into_iter();
    while let Ok((kind, body)) = socket::receive(&mut stream) {
        if kind == socket::TEXT {
            heard(String::from_utf8(body).unwrap());
            for price in prices.by_ref() {
                socket::send(&mut stream, socket::TEXT, price.as_bytes()).unwrap();
            }
        } else if kind == socket::PING {
            let _ = socket::send(&mut stream, socket::PONG, &body);
        }
    }
}
