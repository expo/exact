//! Play real files and streams from this computer through the frame server.
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::Instant,
};

const MASTER: &str = "#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360
360.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080
1080.m3u8
";
const LIMIT: Duration = Duration::from_secs(30);

fn segment(file: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

/// Answer one request. `/stall.m3u8` gets no answer, and `asked` hears when the player hangs up.
fn answer(mut socket: TcpStream, asked: &mpsc::Sender<String>) -> std::io::Result<()> {
    socket.set_read_timeout(Some(LIMIT))?;
    let mut lines = BufReader::new(socket.try_clone()?).lines();
    let Some(line) = lines.next() else {
        return Ok(());
    };
    let line = line?;
    let path = line.split_whitespace().nth(1).unwrap().to_owned();
    let mut start = None;
    for header in lines {
        let header = header?.to_ascii_lowercase();
        if header.is_empty() {
            break;
        }
        if let Some(range) = header.strip_prefix("range: bytes=") {
            start = range.split('-').next().and_then(|n| n.parse().ok());
        }
    }
    let _ = asked.send(path.clone());
    let playlist = |height| {
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n{height}.ts\n#EXT-X-ENDLIST\n")
            .into_bytes()
    };
    let hls = "application/vnd.apple.mpegurl";
    let (kind, body) = match path.as_str() {
        "/stall.m3u8" => {
            if !matches!(socket.read(&mut [0]), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut)
            {
                let _ = asked.send("hung up".into());
            }
            return Ok(());
        }
        "/master.m3u8" => (hls, MASTER.into()),
        "/360.m3u8" => (hls, playlist(360)),
        "/1080.m3u8" => (hls, playlist(1080)),
        "/360.ts" => (
            "video/mp2t",
            segment(include_bytes!(
                "../../../../apple/tool/tests/video/360.ts.gz"
            )),
        ),
        "/1080.ts" => (
            "video/mp2t",
            segment(include_bytes!(
                "../../../../apple/tool/tests/video/1080.ts.gz"
            )),
        ),
        _ => ("video/mp4", include_bytes!("lines.mp4").to_vec()),
    };
    let total = body.len();
    let (status, from) = match start {
        Some(from) if from < total => ("206 Partial Content", from),
        _ => ("200 OK", 0),
    };
    let last = total - 1;
    write!(socket, "HTTP/1.1 {status}\r\nConnection: close\r\nAccept-Ranges: bytes\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n", total - from)?;
    if start.is_some() {
        write!(socket, "Content-Range: bytes {from}-{last}/{total}\r\n")?;
    }
    socket.write_all(b"\r\n")?;
    if !line.starts_with("HEAD ") {
        socket.write_all(&body[from..])?;
    }
    Ok(())
}

/// Ends the server, so that its thread scope can end.
struct Shutdown(SocketAddr);

impl Drop for Shutdown {
    fn drop(&mut self) {
        let _ = TcpStream::connect(self.0);
    }
}

struct Bench {
    player: Playback,
    pictures: display::Pictures,
    woken: mpsc::Receiver<()>,
    asked: mpsc::Receiver<String>,
    track: AudioTrack,
    site: String,
}

impl Bench {
    fn show(&mut self, path: &str) {
        self.track.source = format!("{}{path}", self.site);
    }

    fn turn(&mut self, room: (u32, u32)) -> (Option<AudioEvent>, bool) {
        let video = Video {
            room,
            target: Target::Painter,
            part: None,
            best: Some(false),
        };
        let track = Some(&self.track);
        let (event, _) =
            self.player
                .update(track, Some(0.), Some(1.), Some(video), false, None, || true);
        (event, (self.pictures)(&self.track.source).is_some())
    }

    /// Play to the end or the first error. Returns whether the clip ended and showed a frame.
    fn finish(&mut self, room: (u32, u32)) -> (bool, bool) {
        let deadline = Instant::now() + LIMIT;
        let mut shown = false;
        loop {
            let (event, frame) = self.turn(room);
            shown |= frame;
            match event {
                Some(AudioEvent::Error) => return (false, shown),
                Some(AudioEvent::Ended) => return (true, shown),
                Some(_) => continue,
                None => self
                    .woken
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .unwrap(),
            }
        }
    }
}

fn bench(run: impl FnOnce(&mut Bench)) {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    let site = format!("http://{address}");
    let granted = site.clone();
    let permit = move |url: &str| url.starts_with(&granted);
    let files = MediaFiles::Online(Default::default(), Arc::new(permit));
    let (tell, asked) = mpsc::channel();
    let (wakes, woken) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(move || {
            while let Ok((client, _)) = socket.accept() {
                if matches!(client.peek(&mut [0]), Ok(0)) {
                    break;
                }
                let tell = tell.clone();
                scope.spawn(move || {
                    let _ = answer(client, &tell);
                });
            }
        });
        let _stop = Shutdown(address);
        let wake = move || {
            let _ = wakes.send(());
        };
        let player = Playback::start(scope, 0, files, true, true, wake, |_| {});
        run(&mut Bench {
            pictures: player.pictures(),
            player,
            woken,
            asked,
            track: AudioTrack {
                node: 1,
                generation: 1,
                paused: false,
                source: String::new(),
            },
            site,
        });
    });
}

#[test]
#[ignore = "requires an unmetered Windows PC with Direct3D 11 and the H.264 decoder"]
fn hls_starts_with_the_largest_picture_that_fits() {
    for (room, first) in [((1920, 1080), "/1080.ts"), ((640, 360), "/360.ts")] {
        bench(|bench| {
            bench.show("/master.m3u8");
            assert_eq!(bench.finish(room), (true, true));
            let segment = bench.asked.try_iter().find(|path| path.ends_with(".ts"));
            assert_eq!(segment.as_deref(), Some(first));
        });
    }
}

#[test]
#[ignore = "requires a Windows PC with Direct3D 11 and the H.264 decoder"]
fn a_new_source_hangs_up_on_the_old_one_and_a_refused_one_fails() {
    bench(|bench| {
        bench.show("/stall.m3u8");
        bench.turn((640, 360));
        assert_eq!(bench.asked.recv_timeout(LIMIT).unwrap(), "/stall.m3u8");
        bench.show("/film.mp4");
        assert_eq!(bench.finish((640, 360)), (true, true));
        let deadline = Instant::now() + LIMIT;
        while bench
            .asked
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the player hangs up")
            != "hung up"
        {}
        bench.track.source = "https://refused.invalid/film.mp4".into();
        assert_eq!(bench.finish((640, 360)), (false, false));
    });
}
