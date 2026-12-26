//! The body of a reply, written to an app file (LLP 1185.002 D4).
use super::upload::Window;
use super::*;
use exact_js_ibex::capsec_carriers::CarrierError;
use exact_js_ibex::download::Download;
use exact_linux::worker::Requests;
use std::{path::PathBuf, thread};

const MIB: usize = 1 << 20;

/// Ask for `path` while `server` answers. The answer is the status and the bytes written.
fn save(
    window: &Window,
    path: &str,
    server: impl FnOnce(&mut TcpStream),
) -> Result<(u16, Option<u64>), CarrierError> {
    let (carrier, origin) = window.carrier();
    let to = Some(Download::new(path)?);
    thread::scope(|scope| {
        let asked = scope.spawn(move || {
            let (url, body) = (format!("{origin}/clip"), Vec::new().into());
            let answer = carrier.fetch_to("app", &url, "GET", vec![], body, MIB, to)?;
            Ok((answer.0.status, answer.1.map(|file| file.bytes)))
        });
        server(window.receive().socket.get_mut());
        asked.join().unwrap()
    })
}

fn head(socket: &mut TcpStream, status: &str, length: usize) {
    write!(
        socket,
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n"
    )
    .unwrap();
}

/// Every file below the app's folder.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => found.extend(files(&path)),
            false => found.push(path),
        }
    }
    found
}

#[test]
fn seeded_a_reply_replaces_the_file_once_it_is_whole() {
    let window = Window::new();
    let folder = window.folder.path();
    let clip = folder.join("clips/new/one");
    let bytes: Vec<u8> = (0..12 * MIB).map(|i| (i * 31 / 7) as u8).collect();
    let name = "app:/data/clips/new/one";
    let saved = save(&window, name, |socket| {
        head(socket, "200 OK", bytes.len());
        socket.write_all(&bytes[..MIB]).unwrap();
        assert!(!clip.exists(), "the file is there before its last byte");
        socket.write_all(&bytes[MIB..]).unwrap();
    });
    assert_eq!(saved, Ok((200, Some(bytes.len() as u64))));
    assert!(std::fs::read(&clip).unwrap() == bytes, "the body changed");

    let missing = save(&window, name, |socket| {
        head(socket, "404 Not Found", 4);
        socket.write_all(b"none").unwrap();
    });
    assert_eq!(missing, Ok((404, None)));
    // The server closes the connection before the length it gave.
    let cut = save(&window, name, |socket| {
        head(socket, "200 OK", bytes.len());
        socket.write_all(&bytes[..MIB]).unwrap();
        socket.shutdown(std::net::Shutdown::Both).unwrap();
    });
    assert!(matches!(cut, Err(CarrierError::Transport(_))), "{cut:?}");
    assert!(
        std::fs::read(&clip).unwrap() == bytes,
        "the old file is gone"
    );
    assert_eq!(files(folder), [clip]);
}

#[test]
fn seeded_a_file_outside_the_apps_folder_makes_no_request() {
    let window = Window::new();
    let (carrier, origin) = window.carrier();
    for path in ["app:/tmp/clip", "app:/data/", "app:/data/a%2Fb"] {
        let to = Some(Download::new(path).unwrap());
        let refused = carrier.fetch_to("app", &origin, "GET", vec![], Vec::new().into(), MIB, to);
        let Err(CarrierError::Transport(why)) = refused else {
            panic!("{path} was accepted")
        };
        assert!(why.starts_with(&format!("exactBodyTo: {path}: ")), "{why}");
        assert!(why.contains("below app:/data/"), "{why}");
    }
    assert!(files(window.folder.path()).is_empty());
}

const SAVES: &str = r#"import { fetch } from "exact:http";
function ask(kind) {
    const file = fetch("ORIGIN/" + kind, { exactBodyTo: "app:/data/clips/" + kind }).exactBodyTo;
    return "saved " + file.bytes + " bytes to " + file.path;
}
export { ask };"#;

#[test]
fn seeded_a_function_saves_a_reply_in_the_apps_folder() {
    let folder = tempfile::tempdir().unwrap();
    let mut test = open_with(PAGE, SAVES, |page| {
        let files = &page.script.as_ref().unwrap().files;
        files.keep(Ok(folder.path().into()));
    });
    test.press("move");
    test.next().reply("200 OK", b"abcdefg");
    test.page.says("saved 7 bytes to app:/data/clips/move");
    assert_eq!(
        std::fs::read(folder.path().join("clips/move")).unwrap(),
        b"abcdefg"
    );
}
