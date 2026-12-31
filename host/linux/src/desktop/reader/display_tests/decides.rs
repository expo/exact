//! An app that decides where a page of the web goes.
use super::*;

/// Rows of 25 pixels, each with another way out of the page.
const PAGE: &str = r##"<body style="margin:0"><style>a,form,button{display:block;width:200px;height:25px;margin:0}</style>
<a href="/link">Link</a>
<a href="AWAY/away">Away</a>
<button onclick="setTimeout(() => location = '/script', 1500)">Script</button>
<form action="/get"><button name="reply" value="yes">Get</button></form>
<form action="/post" method="post"><button name="reply" value="yes">Post</button></form>
<a href="/window" target="_blank">Window</a>
<a href="/turn">Turn</a>
<a href="/blank" onclick="document.body.dataset.blank = 1; location = 'about:blank'; return false">Blank</a>
<a href="/self" onclick="location.reload(); return false">Reload</a>
<a href="/back" onclick="history.back(); return false">Back</a>
<a href="#place">Place</a>
<iframe hidden src="/inner"></iframe><div style="height:2000px"></div><p id="place">Place"##;

/// A frame that a message moves.
const FRAME: &str = "<script>onmessage = ({ data }) => data === 'back' ? history.back() : data ? location = data : location.reload()</script>";

/// Serve `PAGE` at every path but `/turn`, which leads to `/end` through `/twice`, and note the
/// method and path of each request.
fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}", listener.local_addr().unwrap());
    let page = PAGE.replace("AWAY", &home.replace("127.0.0.1", "localhost"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (seen, page) = (seen.clone(), page.clone());
            std::thread::spawn(move || {
                let mut stream = stream.unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head);
                let line = head.lines().next().unwrap().replace(" HTTP/1.1", "");
                let nest;
                let (status, body) = match line.as_str() {
                    "GET /turn" => ("302 Found\r\nLocation: /twice", ""),
                    "GET /twice" => ("302 Found\r\nLocation: /end", ""),
                    "GET /inner" => ("200 OK", r#"<script>location = "/moved"</script>"#),
                    "GET /frame" | "GET /other" => ("200 OK", FRAME),
                    // The second is a page in itself. WebKit leaves out the next one.
                    "GET /host" | "GET /nest" => {
                        let inner = line.replace("GET /host", "/frame").replace("GET ", "");
                        nest = format!(
                            r#"{FRAME}<form action="{inner}" method="post"></form><iframe src="{inner}"></iframe>"#
                        );
                        ("200 OK", &*nest)
                    }
                    "GET /moved" => ("200 OK", "Inside"),
                    "GET /refresh" => (
                        "200 OK",
                        r#"<meta http-equiv="refresh" content="0;url=/link">Soon"#,
                    ),
                    _ => ("200 OK", &*page),
                };
                seen.lock().unwrap().push(line);
                let length = body.len();
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}");
            });
        }
    });
    (home, asked)
}

fn asks() -> Page {
    Page::Web {
        sandbox: "allow-scripts allow-forms allow-popups".into(),
        listens: true,
        asks: true,
    }
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool and WebKitGTK 6"]
fn seeded_an_app_decides_about_each_step_of_a_web_page() {
    let (home, asked) = server();
    let opened = Rc::new(Cell::new(0));
    let count = opened.clone();
    let app = Rc::new(App {
        browse: Box::new(move |_| count.set(count.get() + 1)),
        ..App::new(None)
    });
    let away = home.replace("127.0.0.1", "localhost");
    let short = |line: &str| {
        line.replace(&home, "")
            .replace(&away, "AWAY")
            .replace('\n', " ")
    };
    glib::MainContext::default().block_on(async {
        let mut tab = Tab::open(app.clone(), &format!("{home}/first"), asks());
        let trail = RefCell::new(Vec::new());
        // The events up to one, and what the server was asked for since the last call.
        let hears = async |tab: &Tab, last: &str, expected: &[&str], requests: &[&str]| {
            let start = Instant::now();
            loop {
                told(tab, &mut trail.borrow_mut());
                let ends = trail
                    .borrow()
                    .last()
                    .is_some_and(|line| line.starts_with(last));
                if ends {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "{expected:?}: {trail:?}"
                );
                glib::timeout_future(Duration::from_millis(20)).await;
            }
            // Nothing follows it.
            glib::timeout_future(Duration::from_millis(300)).await;
            told(tab, &mut trail.borrow_mut());
            let heard: Vec<_> = trail.take().iter().map(|line| short(line)).collect();
            assert_eq!(heard, expected);
            // The frame in the page goes where it likes and asks for nothing.
            let mut seen = std::mem::take(&mut *asked.lock().unwrap());
            seen.retain(|line| !line.ends_with("/inner") && !line.ends_with("/moved"));
            assert_eq!(seen, requests, "{expected:?}");
        };
        let press = async |tab: &Tab, row: f32| {
            let place = Some((&tab.view(), 20., row * 25. + 12.));
            input(&tab.window, place, &["click", "1"]).await;
        };
        const LOADED: &str = "navigatesuccess";
        const ASKS: &str = "navigate ";
        let arrived = |at: &str, ways: &str| {
            [
                format!("currententrychange {at} {ways}~"),
                "load".into(),
                format!("navigatesuccess {at} {ways}").trim_end().to_owned(),
            ]
        };
        macro_rules! arrives {
            ($at:expr, $ways:expr, $requests:expr) => {
                let lines = arrived($at, $ways);
                let lines = lines.each_ref().map(String::as_str);
                hears(&tab, LOADED, &lines, $requests).await;
            };
        }
        arrives!("/first", "", &["GET /first"]);

        // Each way out asks once, sends nothing, and leaves the page as it is.
        tab.run("document.body.dataset.kept = 1").await;
        for (row, asks) in [
            (0., "push /link"),
            (1., "push AWAY/away"),
            (2., "automatic /script"),
            (3., "form /get?reply=yes"),
            (4., "form /post"),
            (5., "push /window"),
            (6., "push /turn"),
        ] {
            press(&tab, row).await;
            hears(&tab, ASKS, &[&format!("navigate /first  {asks}")], &[]).await;
        }
        assert_eq!(
            tab.run("Number(document.body.dataset.kept)").await,
            Some(1.)
        );
        assert_eq!(tab.address(), format!("{home}/first"));
        // A page without an address, and a place in the page, are no step to decide about.
        press(&tab, 7.).await;
        settles(&tab, "Number(document.body.dataset.blank)").await;
        glib::timeout_future(Duration::from_millis(300)).await;
        assert_eq!(
            tab.run("Number(document.body.dataset.kept)").await,
            Some(1.)
        );

        // An allowed step loads once.
        tab.mount.ask(Ask::Navigate(format!("{home}/link")));
        arrives!("/link", "<", &["GET /link"]);
        // The page loads again and goes back to what the app has allowed.
        press(&tab, 8.).await;
        arrives!("/link", "<", &["GET /link"]);
        tab.mount.ask(Ask::Reload { whole: true });
        arrives!("/link", "<", &["GET /link"]);
        // WebKit has kept that page.
        press(&tab, 9.).await;
        arrives!("/first", ">", &[]);
        press(&tab, 0.).await;
        hears(&tab, ASKS, &["navigate /first > push /link"], &[]).await;
        tab.mount.ask(Ask::Traverse(1));
        arrives!("/link", "<", &[]);

        // Each redirect asks again. A refusal leaves the page before it.
        tab.mount.ask(Ask::Navigate(format!("{home}/turn")));
        hears(
            &tab,
            ASKS,
            &["navigate /link < redirect /twice"],
            &["GET /turn"],
        )
        .await;
        assert_eq!(tab.address(), format!("{home}/link"));
        tab.mount.ask(Ask::Navigate(format!("{home}/twice")));
        hears(
            &tab,
            ASKS,
            &["navigate /link < redirect /end"],
            &["GET /twice"],
        )
        .await;
        press(&tab, 1.).await;
        hears(&tab, ASKS, &["navigate /link < push AWAY/away"], &[]).await;
        tab.mount.ask(Ask::Navigate(format!("{away}/away")));
        arrives!("AWAY/away", "<", &["GET /away"]);

        // A page can leave before it has loaded.
        tab.mount.ask(Ask::Navigate(format!("{home}/refresh")));
        until("the refresh", || {
            told(&tab, &mut trail.borrow_mut());
            let trail = trail.borrow();
            let has = |start: &str| trail.iter().any(|line| line.starts_with(start));
            has(ASKS) && has(LOADED)
        })
        .await;
        let step = trail.take().into_iter().find(|line| line.starts_with(ASKS));
        assert!(step.unwrap().ends_with(&format!("automatic\n{home}/link")));
        assert_eq!(asked.lock().unwrap().split_off(0), ["GET /refresh"]);
        tab.mount.ask(Ask::Navigate(format!("{away}/away")));
        arrives!("AWAY/away", "<", &["GET /away"]);

        // To go through places of the page starts no page, and the page still asks after it.
        press(&tab, 10.).await;
        hears(
            &tab,
            "current",
            &["currententrychange AWAY/away#place <"],
            &[],
        )
        .await;
        tab.mount.ask(Ask::Traverse(-1));
        hears(&tab, "current", &["currententrychange AWAY/away <>"], &[]).await;
        tab.run("scrollTo(0, 0), 1").await;
        press(&tab, 0.).await;
        hears(&tab, ASKS, &["navigate AWAY/away <> push AWAY/link"], &[]).await;

        // An answer after the page was removed does nothing.
        tab.mount.present(None);
        tab.mount.ask(Ask::Navigate(format!("{home}/late")));
        glib::timeout_future(Duration::from_millis(300)).await;
        assert!(tab.mount.root.first_child().is_none());
        tab.window.destroy();

        // The first page can be sent on too. The box is empty until the app decides.
        tab = Tab::open(app.clone(), &format!("{home}/twice"), asks());
        hears(&tab, ASKS, &["navigate   redirect /end"], &["GET /twice"]).await;
        tab.mount.ask(Ask::Navigate(format!("{home}/end")));
        arrives!("/end", "", &["GET /end"]);
        tab.window.destroy();
        assert_eq!(opened.get(), 0, "the browser opened something");
    });
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool and WebKitGTK 6"]
fn seeded_a_frame_in_a_page_takes_no_step_for_it() {
    let (home, asked) = server();
    glib::MainContext::default().block_on(async {
        // The history holds the address of the frame.
        let mut tab = Tab::open(Rc::new(App::new(None)), &format!("{home}/frame"), asks());
        let mut trail = Vec::new();
        for (page, frame) in [("/host", "/frame"), ("/nest", "/nest")] {
            for steps in [
                &[("frames[0].postMessage('', '*')", frame)][..],
                &[
                    ("frames[0].postMessage('/other', '*')", "/other"),
                    ("frames[0].postMessage('back', '*')", frame),
                ],
            ] {
                let loaded = |trail: &[String]| trail.iter().any(|l| l.starts_with("navigates"));
                until("the page before", || {
                    told(&tab, &mut trail);
                    loaded(&trail)
                })
                .await;
                trail.clear();
                tab.mount.ask(Ask::Navigate(format!("{home}{page}")));
                until(page, || {
                    told(&tab, &mut trail);
                    loaded(&trail)
                })
                .await;
                for (script, request) in steps {
                    asked.lock().unwrap().clear();
                    tab.run(script).await;
                    let request = format!("GET {request}");
                    until(script, || asked.lock().unwrap().contains(&request)).await;
                }
                // The page still asks, also for the address of the frame.
                for (script, to) in [
                    ("location = '/link'", "/link"),
                    ("document.forms[0].submit()", frame),
                ] {
                    glib::timeout_future(Duration::from_millis(300)).await;
                    told(&tab, &mut trail);
                    trail.clear();
                    asked.lock().unwrap().clear();
                    tab.run(script).await;
                    until(script, || {
                        told(&tab, &mut trail);
                        !trail.is_empty()
                    })
                    .await;
                    glib::timeout_future(Duration::from_millis(300)).await;
                    told(&tab, &mut trail);
                    let step = format!("{home}{to}");
                    assert!(trail[0].starts_with("navigate "), "{trail:?}");
                    assert!(trail.len() == 1 && trail[0].ends_with(&step), "{trail:?}");
                    assert_eq!(asked.lock().unwrap().split_off(0), [""; 0], "{script}");
                    assert_eq!(tab.address(), format!("{home}{page}"));
                }
                tab.mount.ask(Ask::Reload { whole: false });
            }
        }
        tab.window.destroy();
    });
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool and WebKitGTK 6"]
fn a_document_can_report_automatic_navigation_and_stay() {
    const APP: &str = r#"component App
  state meta = ""
  state count = 0
  state last = ""
  action refresh(e: FrameNavigation)
    preventDefault()
    meta = meta + e.navigationType + " " + e.destination
  action went(e: FrameNavigation)
    preventDefault()
    count = count + 1
    last = e.navigationType + " " + e.destination
  view
    column
      text `Refresh ${meta}`
      text `Attempt ${count} ${last}`
      iframe "data:text/html,<meta http-equiv='refresh' content='0;url=HOME/refresh'>Mail" sandbox="" navigate=refresh -exact-navigation="all" width=400 height=50
      iframe "/mail.html" sandbox="allow-scripts" navigate=went -exact-navigation="all" width=400 height=120
"#;
    let (home, asked) = super::server();
    let mail = r#"<style>body{margin:0}a,button,form{display:block;margin:0;height:40px}</style>
<form action="HOME/send"><button name="q" value="secret">Send</button></form>
<a href="HOME/link">Link</a>
<script>onload=()=>setTimeout(()=>location='HOME/script')</script>"#;
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("mail.html"), mail.replace("HOME", &home)).unwrap();
    let plan = contract::compile(&APP.replace("HOME", &home)).unwrap();
    let app = api::describe(root.path(), &plan, false).unwrap();
    let bytes = api::encode(&app, &plan).unwrap();
    let (app, plan) = api::decode(&bytes).unwrap();
    let passed = Rc::new(Cell::new(false));
    let done = passed.clone();
    glib::spawn_future_local(async move {
        says(&format!("Refresh automatic {home}/refresh")).await;
        says(&format!("Attempt 1 automatic {home}/script")).await;
        let window = window().unwrap();
        let [_, mail] = readers(&window).try_into().unwrap();
        until("the interactive document", || mail.height() == 120).await;
        input(&window, Some((&mail, 15., 15.)), &["click", "1"]).await;
        says(&format!("Attempt 2 form {home}/send")).await;
        input(&window, Some((&mail, 15., 48.)), &["click", "1"]).await;
        says(&format!("Attempt 3 push {home}/link")).await;
        done.set(true);
        window.close();
    });
    super::super::super::super::start::show::<false, ()>(
        app,
        plan,
        Default::default(),
        false,
        |_| Ok(()),
    )
    .unwrap();
    assert!(passed.get());
    assert!(asked.lock().unwrap().is_empty());
}
