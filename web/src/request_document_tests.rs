use super::*;
use std::{io::Cursor, time::Duration};

const FIXTURE: &str = include_str!("../tests/request-adoption/app.contract");
const LIMITS: Limits = Limits {
    requests: 4,
    waves: 3,
    reply_bytes: 1 << 20,
    total_bytes: 1 << 21,
    fetch_timeout: Duration::from_secs(10),
    render_timeout: Duration::from_secs(30),
};

fn server(source: &str) -> Server {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.contract"), source).unwrap();
    let manifest = include_str!("../tests/request-adoption/app.json");
    std::fs::write(dir.path().join("app.json"), manifest).unwrap();
    prepare(dir.path()).unwrap_or_else(|errors| panic!("{errors:?}"))
}

fn answer(url: &str) -> String {
    match url.rsplit_once('/').unwrap() {
        ("https://shop.example/api/product", id) => {
            json!({"name": format!("Lamp {id}"), "price": 40}).to_string()
        }
        ("https://shop.example/api/stock", _) => json!({"left": 3}).to_string(),
        _ => panic!("unexpected request {url}"),
    }
}

fn render(
    server: &Server,
    url: &str,
    limits: Limits,
    reply: impl Fn(&str) -> (u16, String) + Sync,
) -> Answer {
    render_interactive(server, url, limits, |get| {
        let (status, body) = reply(get.url);
        Ok(Upstream {
            status,
            headers: vec![],
            body: Cursor::new(body.into_bytes()),
        })
    })
    .expect("a request route")
}

fn found(url: &str) -> (u16, String) {
    (200, answer(url))
}

/// The data in a document, as a browser reads it, with the attributes of its element.
fn data(html: &str) -> (String, serde_json::Value) {
    let (_, rest) = html
        .split_once("<script type=\"application/json\"")
        .unwrap();
    let (attributes, rest) = rest.split_once('>').unwrap();
    let (text, _) = rest.split_once("</script>").unwrap();
    (attributes.to_owned(), serde_json::from_str(text).unwrap())
}

#[test]
fn the_document_is_the_published_page_with_the_settled_markup_and_its_answers() {
    let server = server(FIXTURE);
    for id in ["7", "8"] {
        let page = render(&server, &format!("/products/{id}"), LIMITS, found);
        assert_eq!((page.status, &page.refusal), (200, &None));
        assert!(page.html.contains(&format!(">Lamp {id}</h1>")), "{page:?}");
        let (attributes, answers) = data(&page.html);
        assert!(attributes.contains(&format!("data-exact-url=\"/products/{id}\"")));
        assert_eq!(
            answers["1"][format!("https://shop.example/api/stock/{id}")],
            json!({"status": 200, "body": "{\"left\":3}"})
        );
        // Everything after the data is the published page's own.
        let (_, scripts) = page
            .html
            .rsplit_once("</script><script data-exact-route")
            .unwrap();
        let shell = server
            .interactive
            .values()
            .next()
            .unwrap()
            .1
            .as_ref()
            .unwrap();
        assert!(shell.parts[3].ends_with(scripts));
        let headers: BTreeMap<_, _> = page.headers().collect();
        assert_eq!(headers["Cache-Control"], "no-store");
    }
}

#[test]
fn a_failure_keeps_what_the_upstream_said_out_of_the_document() {
    let server = server(FIXTURE);
    let page = render(&server, "/products/7", LIMITS, |url| {
        if url.contains("/stock/") {
            (503, "internal detail".into())
        } else {
            found(url)
        }
    });
    assert!(page.html.contains("Ask in the shop"), "{page:?}");
    assert!(!page.html.contains("internal detail"));
    let (_, answers) = data(&page.html);
    assert_eq!(
        answers["1"]["https://shop.example/api/stock/7"],
        json!({"status": 503})
    );
}

#[test]
fn an_answer_over_the_limit_is_named_and_left_to_the_browser() {
    let server = server(FIXTURE);
    let sized = |bytes: usize| {
        let frame = json!({"name": "", "price": 1}).to_string().len();
        let body = json!({"name": "x".repeat(bytes - frame), "price": 1}).to_string();
        assert_eq!(body.len(), bytes);
        render(&server, "/products/7", LIMITS, move |url| {
            if url.contains("/product/") {
                (200, body.clone())
            } else {
                found(url)
            }
        })
    };
    assert!(sized(512 * 1024).left_out.is_empty());
    let page = sized(512 * 1024 + 1);
    assert_eq!(page.left_out, BTreeSet::from(["item".to_owned()]));
    let (attributes, answers) = data(&page.html);
    assert!(
        attributes.starts_with(" data-exact-answers=\"1\"")
            && attributes.contains("data-exact-rest")
    );
    assert_eq!(answers.as_object().unwrap().len(), 1);
}

#[test]
fn the_bounds_and_refusals_of_a_document_without_scripts_hold() {
    let server = server(FIXTURE);
    let limits = Limits {
        requests: 1,
        ..LIMITS
    };
    let over = render(&server, "/products/7", limits, |_| panic!("no request"));
    assert_eq!(over.status, 502);
    assert!(render_interactive(
        &server,
        "/",
        LIMITS,
        |_| -> io::Result<Upstream<Cursor<Vec<u8>>>> { panic!("a build route") }
    )
    .is_none());
    // The form without scripts still refuses the button.
    let plain = render_compiled(
        &server,
        "/products/7",
        LIMITS,
        |_| -> io::Result<Upstream<Cursor<Vec<u8>>>> { panic!("no request") },
    );
    assert!(plain.unwrap().refusal.unwrap().contains("event handlers"));
    let clock = FIXTURE
        .replacen(
            "  action again",
            "  resource local = exactTime()\n  action again",
            1,
        )
        .replacen("text item.name", "text local.locale", 1);
    let page = render(&self::server(&clock), "/products/7", LIMITS, |_| {
        panic!("no request")
    });
    assert_eq!(page.status, 500);
    assert!(page.refusal.unwrap().contains("published shell"));
}

#[test]
fn an_app_without_a_request_route_keeps_its_script() {
    let plan = |source: &str| contract::compile(source).unwrap();
    let census = Census::default();
    let on = plan(FIXTURE);
    assert!(crate::request_answers::enabled(&Plan::new(&on), &census));
    let off = plan(&FIXTURE.replace("render=request", "render=client"));
    assert!(!crate::request_answers::enabled(&Plan::new(&off), &census));
}
