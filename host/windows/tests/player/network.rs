//! Play a real local stream through the frame server and record the first segment.
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    time::Instant,
};

const MASTER: &str = "#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360
360.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080
1080.m3u8
";

fn segment(file: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn answer(
    mut socket: TcpStream,
    asked: &mpsc::Sender<String>,
    video: &[Vec<u8>; 2],
) -> std::io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut lines = BufReader::new(&socket).lines();
    let Some(line) = lines.next() else {
        return Ok(());
    };
    let line = line?;
    let path = line.split_whitespace().nth(1).unwrap();
    for header in lines {
        if header?.is_empty() {
            break;
        }
    }
    let height = if path.starts_with("/1080") {
        "1080"
    } else {
        "360"
    };
    let playlist =
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n{height}.ts\n#EXT-X-ENDLIST\n");
    let mime = "application/vnd.apple.mpegurl";
    let (kind, body) = if path.ends_with(".ts") {
        let _ = asked.send(path.to_owned());
        (
            "video/mp2t",
            video[usize::from(height == "1080")].as_slice(),
        )
    } else if path == "/master.m3u8" {
        (mime, MASTER.as_bytes())
    } else {
        (mime, playlist.as_bytes())
    };
    write!(socket, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n", body.len())?;
    if !line.starts_with("HEAD ") {
        socket.write_all(body)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires an unmetered Windows PC with Direct3D 11 and the H.264 decoder"]
fn hls_starts_with_the_largest_picture_that_fits() {
    for (room, first) in [((1920, 1080), "/1080.ts"), ((640, 360), "/360.ts")] {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let (asked, segments) = mpsc::channel();
        let (wakes, woken) = mpsc::channel();
        let track = AudioTrack {
            node: 1,
            generation: 1,
            paused: false,
            source: format!("http://{address}/master.m3u8"),
        };
        let expected = track.source.clone();
        let files = MediaFiles::Online(Default::default(), Arc::new(move |url| url == expected));
        thread::scope(|scope| {
            let video = [
                segment(include_bytes!(
                    "../../../../apple/tool/tests/video/360.ts.gz"
                )),
                segment(include_bytes!(
                    "../../../../apple/tool/tests/video/1080.ts.gz"
                )),
            ];
            scope.spawn(move || {
                while let Ok((client, _)) = socket.accept() {
                    let mut byte = [0];
                    client
                        .set_read_timeout(Some(Duration::from_secs(10)))
                        .unwrap();
                    if matches!(client.peek(&mut byte), Ok(0)) {
                        break;
                    }
                    let _ = answer(client, &asked, &video);
                }
            });
            struct Shutdown(std::net::SocketAddr);
            impl Drop for Shutdown {
                fn drop(&mut self) {
                    let _ = TcpStream::connect(self.0);
                }
            }
            let _stop = Shutdown(address);
            let player = Playback::start(
                scope,
                0,
                files,
                true,
                true,
                move || {
                    let _ = wakes.send(());
                },
                |_| {},
            );
            let mut pictures = player.pictures();
            let deadline = Instant::now() + Duration::from_secs(30);
            let mut frame = false;
            loop {
                let video = Video {
                    room,
                    target: Target::Painter,
                    part: None,
                    best: Some(false),
                };
                let (event, _) = player.update(
                    Some(&track),
                    Some(0.),
                    Some(1.),
                    Some(video),
                    false,
                    None,
                    || true,
                );
                frame |= pictures(&track.source).is_some();
                match event {
                    Some(AudioEvent::Error) => panic!("could not play the local stream"),
                    Some(AudioEvent::Ended) => break,
                    Some(_) => continue,
                    None => woken
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .unwrap(),
                }
            }
            assert!(frame);
            assert_eq!(segments.try_recv().unwrap(), first);
        });
    }
}
