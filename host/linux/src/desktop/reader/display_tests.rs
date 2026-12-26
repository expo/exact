//! Pages in a real window. WebKit runs here without its own sandbox when the system has none.
use super::*;
use gtk4::{gdk, Window};
use std::{
    io::{Read as _, Write as _},
    process::{Command, Stdio},
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

const APP: &str = r#"component App:
  state loads = 0
  state said = "nothing"
  action loaded:
    loads = loads + 1
  action heard(text: string):
    said = text
  action post:
    postMessage("hello", "deck")
  action again:
    reload("mail")
  view:
    scroll width="100%" height="100%":
      text "Above"
      iframe id="mail" "/mail.html" sandbox="" load=loaded width="100%"
      text `Loads ${loads}`
      iframe id="deck" "/deck.html" sandbox="allow-scripts" message=heard width="100%"
      text `Said ${said}`
      button "Post" press=post
      button "Again" press=again
      column height=600 flex-shrink=0
        text "End"
"#;
const MAIL: &str = r#"<style>body{margin:0;height:60px;background:#00ff00}</style><body><script>document.body.style.background = "red"</script>"#;
const DECK: &str = r#"<style>body{margin:0;height:80px;background:#0000ff}</style><input style="width:90%;height:30px" onfocus="parent.postMessage('focus', '*')" onkeydown="if (event.key == 'x') parent.postMessage('typed', '*')"><script>
addEventListener("mousedown", () => parent.postMessage("press", "*"));
addEventListener("message", event => { if (event.source !== null) return; parent.postMessage("heard " + event.data, "*"); location = "about:blank"; });
</script>"#;

/// Every widget of the window, in order.
fn widgets(window: &Window) -> Vec<Widget> {
    let mut found = Vec::new();
    let mut next = Vec::from_iter(window.child());
    while let Some(widget) = next.pop() {
        next.extend(std::iter::successors(widget.last_child(), |w| {
            w.prev_sibling()
        }));
        found.push(widget);
    }
    found
}

fn window() -> Option<Window> {
    Window::list_toplevels().pop().and_downcast()
}

fn text(start: &str) -> Option<String> {
    let labels = widgets(&window()?).into_iter();
    let mut texts = labels.filter_map(|w| Some(w.downcast::<Label>().ok()?.text()));
    texts.find(|t| t.starts_with(start)).map(String::from)
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        if start.elapsed() >= Duration::from_secs(10) {
            // The presenter returns when its window closes, and the test then fails.
            window().inspect(|window| window.close());
            panic!("{what}");
        }
        glib::timeout_future(Duration::from_millis(20)).await;
    }
}

async fn says(expected: &str) {
    let start = expected.split(' ').next().unwrap();
    let mut last = None;
    until(expected, || {
        let now = text(start);
        if now != last {
            eprintln!("{now:?}");
            last = now.clone();
        }
        now.as_deref() == Some(expected)
    })
    .await;
}

/// The colour that the window shows at a place in it.
fn pixel(window: &Window, x: f32, y: f32) -> [u8; 3] {
    let paintable = gtk4::WidgetPaintable::new(Some(window));
    let snapshot = gtk4::Snapshot::new();
    let (w, h) = (window.width(), window.height());
    paintable.snapshot(&snapshot, w.into(), h.into());
    let area = gtk4::graphene::Rect::new(0., 0., w as f32, h as f32);
    let Some(node) = snapshot.to_node() else {
        return [0; 3]; // The window has not drawn yet.
    };
    let texture = window.renderer().unwrap().render_texture(node, Some(&area));
    let mut pixels = vec![0; (w * h * 4) as usize];
    gdk::prelude::TextureExtManual::download(&texture, &mut pixels, w as usize * 4);
    let at = (y as i32 * w + x as i32) as usize * 4;
    [pixels[at + 2], pixels[at + 1], pixels[at]]
}

async fn xdotool(args: &[&str]) -> String {
    let mut run = Command::new("xdotool");
    let mut child = run.args(args).stdout(Stdio::piped()).spawn().unwrap();
    until("xdotool", || child.try_wait().unwrap().is_some()).await;
    std::io::read_to_string(child.stdout.unwrap()).unwrap()
}

/// Move the real pointer into a widget or type a key.
async fn input(window: &Window, at: Option<(&Widget, f32, f32)>, args: &[&str]) {
    // The name of the window becomes its number on the display.
    let known = |window: &Window| Some(window.title()?.strip_prefix("Window ")?.to_owned());
    while known(window).is_none() {
        let title = format!("Reader-{}", std::process::id());
        window.set_title(Some(&title));
        glib::timeout_future(Duration::from_millis(50)).await;
        let found = xdotool(&["search", "--onlyvisible", "--name", &title]).await;
        if let Some(id) = found.lines().next() {
            window.set_title(Some(&format!("Window {id}")));
        }
    }
    let id = known(window).unwrap();
    if let Some((widget, x, y)) = at {
        let place = gtk4::graphene::Point::new(x, y);
        let place = widget.compute_point(window, &place).unwrap();
        let (dx, dy) = window.surface_transform();
        let x = (f64::from(place.x()) + dx).round().to_string();
        let y = (f64::from(place.y()) + dy).round().to_string();
        xdotool(&["mousemove", "--window", &id, &x, &y]).await;
    } else {
        xdotool(&["windowfocus", &id]).await;
    }
    xdotool(args).await;
}

fn readers(window: &Window) -> Vec<Widget> {
    let mut found = widgets(window);
    found.retain(|w| w.has_css_class("exact-reader"));
    found
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool and WebKitGTK 6"]
fn seeded_documents_show_between_native_text_and_talk_with_the_app() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("mail.html"), MAIL).unwrap();
    std::fs::write(root.path().join("deck.html"), DECK).unwrap();
    let plan = contract::compile(APP).unwrap();
    let app = api::describe(root.path(), &plan, false).unwrap();
    let bytes = api::encode(&app, &plan).unwrap();
    let (app, plan) = api::decode(&bytes).unwrap();
    let passed = Rc::new(Cell::new(false));
    let done = passed.clone();
    glib::spawn_future_local(async move {
        says("Loads 1").await;
        let window = window().unwrap();
        let [mail, deck] = readers(&window).try_into().unwrap();
        until("the heights of the documents", || {
            (mail.height(), deck.height()) == (60, 80)
        })
        .await;
        // The passive document keeps its colour, since its script did not run.
        let colour = |w: &Widget| {
            let place = gtk4::graphene::Point::new(300., 50.);
            let place = w.compute_point(&window, &place).unwrap();
            pixel(&window, place.x(), place.y())
        };
        until("the passive page", || colour(&mail) == [0, 255, 0]).await;
        until("the page with scripts", || colour(&deck) == [0, 0, 255]).await;

        input(&window, Some((&deck, 300., 60.)), &["click", "1"]).await;
        says("Said press").await;

        let press = |name: &str| {
            let mut found = widgets(&window).into_iter();
            let button =
                found.find(|w| w.is::<gtk4::Button>() && widget_text(w).as_deref() == Some(name));
            button.unwrap().downcast::<gtk4::Button>().unwrap()
        };
        press("Post").emit_clicked();
        says("Said heard hello").await;
        press("Again").emit_clicked();
        says("Loads 2").await;

        // Tab goes from the passive page into the field of the other one, and out again.
        mail.grab_focus();
        input(&window, None, &["key", "Tab"]).await;
        says("Said focus").await;
        input(&window, None, &["key", "x"]).await;
        says("Said typed").await;
        let post = press("Post");
        input(&window, None, &["key", "Tab"]).await;
        until("Tab leaves the page", || post.has_focus()).await;
        input(&window, None, &["key", "shift+Tab"]).await;
        says("Said focus").await;
        input(&window, None, &["key", "shift+Tab"]).await;
        until("Shift+Tab leaves the page", || mail.has_focus()).await;

        // The wheel over a page moves the page of the app.
        let top = || mail.compute_bounds(&window).unwrap().y();
        let before = top();
        input(
            &window,
            Some((&mail, 300., 30.)),
            &["click", "5", "click", "5"],
        )
        .await;
        until("the page scrolls", || top() < before).await;
        done.set(true);
        window.close();
    });
    super::super::super::start::show::<false, ()>(app, plan, Default::default(), false, |_| Ok(()))
        .unwrap();
    assert!(passed.get());
}

fn widget_text(widget: &Widget) -> Option<String> {
    let label = widget.first_child()?.downcast::<Label>().ok()?;
    Some(label.text().into())
}

/// A window with one page of the web, whose worker approves everything.
struct Tab {
    window: Window,
    mount: Mount,
    actions: mpsc::Receiver<Action>,
    loads: Cell<u32>,
}

impl Tab {
    fn new(app: Rc<App>, address: &str, sandbox: &str) -> Self {
        let (tx, actions) = mpsc::channel();
        let mut mount = Mount::new(tx, app);
        mount.root.set_size_request(400, 300);
        let window = Window::builder().child(&mount.root).build();
        window.present();
        let target = exact_scene::Target::new(1, 1, 1);
        let grant = Grant {
            visit: 1,
            session: 1,
            target,
            resource: 1,
            source: address.into(),
        };
        let (width, pixels) = (400., 400);
        mount.open(
            grant,
            Some(Page::Web(sandbox.into())),
            Size { width, pixels },
        );
        let loads = Cell::new(0);
        Self {
            window,
            mount,
            actions,
            loads,
        }
    }

    fn loads(&self) -> u32 {
        for action in self.actions.try_iter() {
            match action {
                Action::Approve(_, answer) => drop(answer.send(true)),
                Action::Measured(m) => {
                    assert!(m.size.is_none());
                    self.loads.set(self.loads.get() + 1);
                }
                _ => {}
            }
        }
        self.loads.get()
    }

    fn view(&self) -> Widget {
        self.mount.root.first_child().unwrap()
    }

    fn address(&self) -> String {
        let webkit = self.mount.app.webkit().unwrap();
        webkit.address(&self.view()).unwrap_or_default()
    }

    async fn run(&self, script: &'static str) -> Option<f64> {
        let webkit = self.mount.app.webkit().unwrap();
        webkit.evaluate(&self.view(), script, Some("test")).await
    }
}

type Asked = Arc<Mutex<Vec<(String, String)>>>;

/// Serve one page at every path and note each path with the head of its request.
fn server() -> (String, Asked) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}", listener.local_addr().unwrap());
    let asked = Asked::default();
    let (seen, port) = (asked.clone(), listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        // WebKit also opens connections that it may use later.
        for stream in listener.incoming() {
            let seen = seen.clone();
            std::thread::spawn(move || answer(stream.unwrap(), port, &seen));
        }
    });
    (home, asked)
}

fn answer(mut stream: std::net::TcpStream, port: u16, seen: &Asked) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            return;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
    let inner = match path.as_str() {
        "/again" => format!("http://localhost:{port}/inner"),
        _ => "about:blank".into(),
    };
    let body = format!(
        r#"<body style="margin:0"><style>a{{display:block;height:100px}}</style><a href="http://localhost:{port}/other">Out</a><a href="/next">Next</a><a href="file:///etc/hostname">File</a><script>document.body.dataset.ran = 1; if (location.pathname == "/leave") location = "http://localhost:{port}/left"</script><button style="display:block;height:100px" onclick="location = 'http://localhost:{port}/left'">Leave</button><iframe hidden src="{inner}"></iframe>"#
    );
    seen.lock().unwrap().push((path, head));
    let length = body.len();
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nSet-Cookie: seen=1; Max-Age=600\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool and WebKitGTK 6"]
fn seeded_a_web_page_stays_at_its_address_and_in_its_sandbox() {
    const RAN: &str = "Number(document.body.dataset.ran || 0)";
    let (home, asked) = server();
    let folder = tempfile::tempdir().unwrap();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let app = |folder: PathBuf| {
        let list = opened.clone();
        Rc::new(App {
            browse: Box::new(move |address| list.borrow_mut().push(address.to_owned())),
            ..App::new(Some(folder))
        })
    };
    let shared = app(folder.path().into());
    glib::MainContext::default().block_on(async {
        let first = Tab::new(shared.clone(), &format!("{home}/first"), "");
        until("the first page", || first.loads() == 1).await;
        assert_eq!(first.run(RAN).await, Some(0.), "a script ran");

        let press = async |tab: &Tab, y: f32| {
            input(&tab.window, Some((&tab.view(), 20., y)), &["click", "1"]).await;
        };
        press(&first, 150.).await;
        until("a link inside the site", || first.loads() == 2).await;
        assert_eq!(first.address(), format!("{home}/next"));
        press(&first, 50.).await;
        until("a link that leaves", || !opened.borrow().is_empty()).await;
        assert!(opened.borrow()[0].ends_with("/other"), "{opened:?}");
        press(&first, 250.).await;
        glib::timeout_future(Duration::from_millis(500)).await;
        assert_eq!(first.address(), format!("{home}/next"));
        assert_eq!((first.loads(), opened.borrow().len()), (2, 1));
        first.window.destroy();

        // A script cannot leave the site, and opens nothing without a press.
        let leaves = Tab::new(shared.clone(), &format!("{home}/leave"), "allow-scripts");
        until("a page with scripts", || leaves.loads() == 1).await;
        glib::timeout_future(Duration::from_millis(500)).await;
        assert_eq!(leaves.run(RAN).await, Some(1.));
        press(&leaves, 350.).await;
        glib::timeout_future(Duration::from_millis(500)).await;
        assert_eq!(leaves.address(), format!("{home}/leave"));
        assert_eq!(opened.borrow().len(), 1);
        press(&leaves, 50.).await;
        until("a link from a page with scripts", || {
            opened.borrow().len() == 2
        })
        .await;
        let went = |path: &str| asked.lock().unwrap().iter().any(|(at, _)| at == path);
        assert!(!went("/left"), "the other site had a request");
        leaves.window.destroy();

        let mut again = Tab::new(shared.clone(), &format!("{home}/again"), "allow-scripts");
        for (loads, whole) in [(1, false), (2, true)] {
            until("a page to load again", || again.loads() == loads).await;
            again.mount.ask(Ask::Reload { whole });
        }
        until("the last load", || again.loads() == 3).await;
        let heads = asked.lock().unwrap().clone();
        let heads = heads.iter().filter(|(path, _)| path == "/again");
        let past_caches = heads.map(|(_, head)| head.contains("Cache-Control: no-cache"));
        assert_eq!(past_caches.collect::<Vec<_>>(), [false, false, true]);
        assert!(went("/inner"), "a frame of a page shows another site");
        again.window.destroy();

        // Only `allow-same-origin` keeps a cookie for the next start of the app.
        for (path, sandbox, start, kept) in [
            ("/a", "", 1, false),
            ("/b", "", 2, false),
            ("/c", "allow-same-origin", 3, false),
            ("/d", "allow-same-origin", 3, true),
        ] {
            let folder = folder.path().join(format!("{start}"));
            let tab = Tab::new(app(folder.clone()), &format!("{home}{path}"), sandbox);
            until(path, || tab.loads() == 1).await;
            glib::timeout_future(Duration::from_millis(1500)).await;
            let list = asked.lock().unwrap().clone();
            let sent = list.iter().find(|(at, _)| at == path);
            let sent = sent.map(|(_, head)| head.contains("seen=1"));
            assert_eq!(sent, Some(kept), "{path}: {list:?}");
            assert_eq!(folder.exists(), !sandbox.is_empty());
            tab.window.destroy();
        }
    });
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_a_page_without_the_library_names_the_package_and_logs_it_once() {
    if std::env::var_os("EXACT_TEST_NO_WEBKIT").is_some() {
        gtk4::init().unwrap();
        let app = Rc::new(App {
            library: "libexact-missing.so.0",
            ..App::new(None)
        });
        for _ in 0..2 {
            let tab = Tab::new(app.clone(), "https://example.invalid/", "");
            let label = tab.view().downcast::<Label>().unwrap();
            assert_eq!(label.text(), MISSING);
            // Its first line is inside the box.
            let ink = || {
                (0..200)
                    .any(|at| pixel(&tab.window, at as f32, 8.) != pixel(&tab.window, 399., 299.))
            };
            glib::MainContext::default().block_on(until("the text", ink));
        }
        return;
    }
    let name = "desktop::reader::tests::display::seeded_a_page_without_the_library_names_the_package_and_logs_it_once";
    let run = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--ignored", "--nocapture"])
        .env("EXACT_TEST_NO_WEBKIT", "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{log}");
    assert_eq!(log.matches("libwebkitgtk-6.0-4").count(), 1, "{log}");
}
