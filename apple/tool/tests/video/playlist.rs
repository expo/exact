//! Serve two seconds of solid blue at each resolution. Observe requests because
//! the picture can already have changed by the time a player reports its size.
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    time::Duration,
};

fn segment(height: u32) -> Vec<u8> {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apple/tool/tests/video");
    let out = Command::new("gzip")
        .arg("-dc")
        .arg(root.join(format!("{height}.ts.gz")))
        .output()
        .unwrap();
    assert!(out.status.success());
    out.stdout
}

pub fn check(run: impl FnOnce(&str)) {
    let small = segment(360);
    let large = segment(1080);
    // The solid frame compresses to 16 KiB. Pad the recovery transfer to two
    // seconds at 900 kbit/s so loopback scheduling does not dominate its rate.
    let mut recovery = small.clone();
    let mut null_packet = [0xff; 188];
    null_packet[..4].copy_from_slice(&[0x47, 0x1f, 0xff, 0x10]);
    while recovery.len() + 188 <= 225_000 {
        recovery.extend_from_slice(&null_packet);
    }
    // A media playlist can name its key even when the master has no session key.
    let mut cipher = Command::new("openssl")
        .args([
            "enc",
            "-aes-128-cbc",
            "-K",
            "00000000000000000000000000000000",
            "-iv",
            "00000000000000000000000000000000",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    cipher.stdin.take().unwrap().write_all(&small).unwrap();
    let encrypted = cipher.wait_with_output().unwrap();
    assert!(encrypted.status.success());
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        let mut transfers = Vec::new();
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut lines = BufReader::new(&socket).lines();
            let Some(Ok(line)) = lines.next() else {
                continue;
            };
            let Some(path) = line.split_whitespace().nth(1) else {
                continue;
            };
            if path == "/stop" {
                break;
            }
            for line in lines {
                if line.unwrap_or_default().is_empty() {
                    break;
                }
            }
            if path == "/redirect/master.m3u8" {
                let _ = write!(
                    socket,
                    "HTTP/1.1 302 Found\r\nLocation: /target/master.m3u8\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                continue;
            }
            if path == "/target/master.m3u8" {
                requests.push(path.to_owned());
            }
            if path == "/live/1080.m3u8" {
                // The other playlist rules out preparation. Hold this response until cancellation.
                transfers.push(std::thread::spawn(move || {
                    let mut byte = [0];
                    // The request itself times out at three seconds.
                    socket
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    if let Err(error) = std::io::Read::read(&mut socket, &mut byte) {
                        assert_eq!(error.kind(), std::io::ErrorKind::ConnectionReset);
                    }
                }));
                continue;
            }
            const LOW: &str = "#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360\n360.m3u8\n";
            const HIGH: &str =
                "#EXT-X-STREAM-INF:BANDWIDTH=7500000,AVERAGE-BANDWIDTH=6000000,RESOLUTION=1920x1080\n1080.m3u8\n";
            let master;
            let file = path.rsplit('/').next().unwrap();
            let body: &[u8] = match file {
                "master.m3u8" if path.starts_with("/ranges/") => {
                    let high = HIGH.replace("BANDWIDTH=7500000,", "X-NOTE=\"a,AVERAGE-BANDWIDTH=1,b\", BANDWIDTH=7500000, ");
                    master = format!("#EXTM3U\n{LOW}{high}");
                    master.as_bytes()
                }
                "master.m3u8" => {
                    let padding = if path.starts_with("/oversize/") { 128 * 1024 } else { 0 };
                    let low = LOW.repeat(if path.starts_with("/many/") { 8 } else { 1 });
                    master = format!("#EXTM3U\n{}{low}{HIGH}", "\n".repeat(padding));
                    master.as_bytes()
                }
                "360.m3u8" if path.starts_with("/live/") => b"#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n360.ts\n",
                "360.m3u8" if path.starts_with("/encrypted/") => b"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-KEY:METHOD=AES-128,URI=\"key\"\n#EXTINF:2,\nencrypted.ts\n#EXT-X-ENDLIST\n",
                "key" => &[0; 16],
                "encrypted.ts" => &encrypted.stdout,
                "360.m3u8" => b"#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n360.ts\n#EXT-X-ENDLIST\n",
                "1080.m3u8" => b"#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n1080.ts\n#EXT-X-ENDLIST\n",
                "360.ts" if path == "/second/360.ts" => &recovery,
                "360.ts" => &small,
                "1080.ts" => &large,
                _ => continue,
            };
            let mime = if file == "key" {
                "application/octet-stream"
            } else if file.ends_with(".ts") {
                requests.push(path.to_owned());
                "video/mp2t"
            } else {
                "application/vnd.apple.mpegurl"
            };
            let _ = write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let delay = match path {
                "/slow/1080.ts" => 300, // Force a switch during playback.
                "/limited/1080.ts" | "/limited/360.ts" => 20,
                _ => {
                    let _ = socket.write_all(body);
                    continue;
                }
            };
            let data = body.to_owned();
            transfers.push(std::thread::spawn(move || {
                for chunk in data.chunks(1024) {
                    if socket.write_all(chunk).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(delay));
                }
            }));
        }
        for transfer in transfers {
            transfer.join().unwrap();
        }
        requests
    });
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run(&format!("http://{addr}"))
    }));
    TcpStream::connect(addr)
        .unwrap()
        .write_all(b"GET /stop HTTP/1.0\r\n\r\n")
        .unwrap();
    let requests = server.join().unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
    assert!(
        requests.iter().any(|p| p == "/small/360.ts"),
        "{requests:?}"
    );
    assert!(
        !requests.iter().any(|p| p == "/small/1080.ts"),
        "{requests:?}"
    );
    assert!(
        requests.iter().any(|p| p == "/encrypted/encrypted.ts"),
        "{requests:?}"
    );
    assert!(
        requests
            .iter()
            .any(|p| matches!(p.as_str(), "/large/360.ts" | "/large/1080.ts")),
        "{requests:?}"
    );
    assert!(!requests.iter().any(|p| p == "/target/master.m3u8"));
    for (name, height) in [
        ("limited", 1080),
        ("second", 360),
        ("recovered", 1080),
        ("best", 1080),
        ("slow", 1080),
    ] {
        let prefix = format!("/{name}/");
        assert_eq!(
            requests.iter().find(|p| p.starts_with(&prefix)),
            Some(&format!("{prefix}{height}.ts")),
            "{requests:?}"
        );
    }
    assert!(requests.iter().any(|p| p == "/slow/360.ts"), "{requests:?}");
    assert!(requests.iter().any(|p| p == "/tiny/360.ts"), "{requests:?}");
    assert!(
        !requests.iter().any(|p| p == "/tiny/1080.ts"),
        "{requests:?}"
    );
}
