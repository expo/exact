//! `host.windows.pictureCache` in an app with code of its own, a write and a stream
//! (LLP 1162.003 D3).
#![cfg(all(
    feature = "picture-cache",
    feature = "modules",
    feature = "streams-only"
))]
mod support;
use exact_module_schema::{local, Target};
use exact_windows::Display;
use exact_windows_api::{admit, describe, encode, App, Art};
use exact_windows_app::{check_linked, modules::*, saved::Folder};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::mpsc,
};
use support::*;

const BUILT: &str = "this build";
const PAGE: &str = r#"use unit from "local/meter"

type Edit = { text: string }

source thumb(id: string, token: string) -> Image:
  url "ORIGIN/thumb/{id}"
  header "Authorization" "Bearer {token}"

source edits() -> Edit:
  url "ORIGIN/edits"

source like(id: string) -> number:
  url "ORIGIN/like"
  method "POST"
  body json

component App:
  state userId = "USER"
  state token = "TOKEN"
  state top = 0
  state said = ""
  derive shown = userId == "" ? [] : range(6).map(i => `p${top * 3 + i}`)
  resource pictures = thumb(id, token) for id in shown
  resource label = unit(count=1) as shape string else empty()
  resource edit = edits() as shape Edit else empty()
  mutation liked as shape number
  derive there = shown.filter((id, i) => (pictures.at(i)?.width ?? 0) == 40).length
  action hear:
    said = edit.text
  action down:
    top = top + 1
  action up:
    top = top - 1
  action love:
    send liked = like("p0")
  action leave:
    userId = ""
    token = ""
  view:
    column align-items="start":
      text `${label}, ${said}, ${there} from row ${top}, ${match liked { case some(n) => n, case none => 0 }} likes`
      row:
        button "Down" press=down testId="down"
        button "Up" press=up testId="up"
        button "Like" press=love testId="like"
        button "Sign out" press=leave testId="leave"
      for r in range(2) key=r:
        row:
          for c in range(3) key=c:
            image (pictures.at(r * 3 + c)?.src ?? "") alt="" width=40 height=20 testId=`cell${r * 3 + c}`
"#;

/// The app's Rust.
struct Meter;

impl Service for Meter {
    fn invoke(&mut self, _: &Context, name: &str, _: &Fields) -> Result<Json, String> {
        assert_eq!(name, "unit");
        Ok("From Rust".into())
    }
}

/// Answer the pictures, the write and the stream, and give the path of each picture.
fn serve_photos() -> (String, mpsc::Receiver<String>) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", server.local_addr().unwrap());
    let (asked, pictures) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let asked = asked.clone();
            std::thread::spawn(move || answer(stream.unwrap(), &asked));
        }
    });
    (origin, pictures)
}

fn answer(mut stream: TcpStream, asked: &mpsc::Sender<String>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let lines = reader.by_ref().lines().map_while(Result::ok);
    let head: Vec<_> = lines.take_while(|line| !line.is_empty()).collect();
    let Some(path) = head.first().and_then(|line| line.split(' ').nth(1)) else {
        return;
    };
    let field = |name: &str| {
        head.iter()
            .filter_map(|line| line.split_once(": "))
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    };
    let (kind, body) = match path.strip_prefix("/thumb/p") {
        Some(number) => {
            assert!(field("authorization").is_some_and(|v| v.starts_with("Bearer ")));
            asked.send(path.into()).unwrap();
            ("image/png", png(number.parse().unwrap()))
        }
        None if path == "/like" => {
            let mut body = vec![0; field("content-length").unwrap().parse().unwrap()];
            reader.read_exact(&mut body).unwrap();
            ("application/json", b"7".into())
        }
        None => {
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
            let _ = write!(stream, "{head}data: {{\"text\":\"live\"}}\n\n");
            // The page closes the stream.
            let _ = reader.read(&mut [0]);
            return;
        }
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

fn png(value: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 40, 20);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[value; 800]).unwrap();
    writer.finish().unwrap();
    bytes
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &to),
            false => drop(fs::copy(entry.path(), to).unwrap()),
        }
    }
}

/// Start the app of `root` as its own program does.
fn start(root: &Path, source: &str) -> Page {
    fs::write(root.join("app.contract"), source).unwrap();
    let compiled = contract::CompileSession::new()
        .compile_path_ported_for_target(&root.join("app.contract"), "windows")
        .unwrap_or_else(|errors| panic!("{}", contract::format_compile_errors(&errors)));
    let contract::PortCompiled::Ordinary(plan, _) = compiled else {
        panic!("the app has no collection")
    };
    let app = App {
        providers: Some(BUILT.into()),
        streams: "edit hear - - 60000 1 0".into(),
        ..describe(root, false).unwrap()
    };
    let runner = admit(&plan, &app).unwrap_or_else(|why| panic!("{}", why[0].message));
    assert_eq!(runner, Runner::Streams);
    let bytes = encode(&app, &plan, &Art::default()).unwrap();
    let schema = local::load(root, "local/meter", Target::Windows).unwrap();
    let schema = serde_json::to_vec(&schema).unwrap();
    let packages = || Ok(vec![Package::linked(&schema, || Box::new(Meter))?]);
    let data = root.join("data");
    let link = link(BUILT, packages, |_| Some(data.clone()));
    let (_, plan, mut page) = check_linked(&bytes, runner, link).unwrap();
    // A page with modules keeps its folder until the process ends. This process opens it again.
    let modules = page.modules.take();
    let folder = Folder::open(data.join("state")).unwrap().unwrap();
    page.keep(folder, |e| panic!("{e}")).unwrap();
    page.modules = modules;
    Page::open(|wake| Display::with_calls(plan, page, SIZE, 96, wake).unwrap())
}

#[test]
fn an_app_with_rust_a_write_and_a_stream_keeps_its_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let meter = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/meter");
    copy(&meter, root);
    let json = r#"{"app":{"id":"org.example.photos","name":"Photos"},"packages":["local/meter"],"grants":["clipboard.write","device.meter"],"host":{"windows":{"pictureCache":{"account":"userId","sources":["thumb"]}}}}"#;
    fs::write(root.join("app.json"), json).unwrap();
    let (origin, pictures) = serve_photos();
    // Scroll two rows down and back. The first six cells then leave and return.
    let visit = |user: &str, token: &str| {
        let source = PAGE.replace("ORIGIN", &origin).replace("USER", user);
        let mut page = start(root, &source.replace("TOKEN", token));
        page.says("From Rust, live, 6 from row 0, 0 likes");
        for (press, row) in [("down", 1), ("down", 2), ("up", 1), ("up", 0)] {
            click(&mut page.display, press);
            page.says(&format!("From Rust, live, 6 from row {row}, 0 likes"));
        }
        click(&mut page.display, "like");
        page.says("6 from row 0, 7 likes");
        let mut asked: Vec<_> = pictures.try_iter().collect();
        asked.sort_unstable();
        (page, asked)
    };
    let mut each: Vec<_> = (0..12).map(|i| format!("/thumb/p{i}")).collect();
    each.sort_unstable();
    let none: [String; 0] = [];
    let saved = || {
        let files = fs::read_dir(root.join("data/state/pictures")).unwrap();
        files
            .filter(|f| f.as_ref().unwrap().file_name() != "lock")
            .count()
    };

    assert_eq!(visit("one", "first").1, each, "a picture is asked for once");
    assert_eq!(
        visit("one", "next").1,
        none,
        "after a restart with a new token"
    );
    assert_eq!(visit("two", "next").1, each, "for another account");
    assert_eq!(saved(), 24);
    let (mut page, asked) = visit("one", "next");
    assert_eq!(asked, none, "back in the first account");
    click(&mut page.display, "leave");
    page.says("0 from row 0");
    assert_eq!(saved(), 0, "after the sign-out");
    drop(page);
    assert_eq!(visit("one", "next").1, each, "signed in again");
}
