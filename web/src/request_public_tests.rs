use super::*;
use std::{io::Cursor, sync::Barrier, sync::Mutex, time::Duration};

const FIXTURE: &str = include_str!("../tests/request-public/app.contract");
const APP: &str = include_str!("../tests/request-public/app.ts");
const LIMITS: Limits = Limits {
    requests: 4,
    waves: 3,
    reply_bytes: 1 << 20,
    total_bytes: 1 << 21,
    fetch_timeout: Duration::from_secs(10),
    render_timeout: Duration::from_secs(30),
};

fn prepared(source: &str, app: &str, public: &[&str]) -> Result<Server, String> {
    let manifest = include_str!("../tests/request-public/app.json");
    prepared_with(manifest, source, app, public)
}

fn prepared_with(
    manifest: &str,
    source: &str,
    app: &str,
    public: &[&str],
) -> Result<Server, String> {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("app.contract", source),
        ("app.ts", app),
        ("app.json", manifest),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    prepare_public(dir.path(), public).map_err(|errors| errors[0].message.clone())
}

fn server(source: &str) -> Server {
    prepared(source, APP, &["lookup"]).unwrap()
}

fn edit(edits: &[(&str, &str)]) -> String {
    edits.iter().fold(FIXTURE.to_owned(), |source, (from, to)| {
        assert_eq!(source.matches(from).count(), 1, "{from}");
        source.replacen(from, to, 1)
    })
}

fn no_get(get: Get<'_>) -> io::Result<Upstream<io::Empty>> {
    panic!("unexpected GET {}", get.url)
}

fn ask(
    server: &Server,
    limits: Limits,
    resolve: impl Fn(Ask<'_>) -> Result<Json, CallFailure> + Sync,
) -> Answer {
    render_public(server, "/details/7", limits, no_get, resolve).expect("a request route")
}

fn data(html: &str) -> Json {
    let (_, rest) = html
        .split_once("<script type=\"application/json\"")
        .unwrap();
    let (_, rest) = rest.split_once('>').unwrap();
    serde_json::from_str(rest.split_once("</script>").unwrap().0).unwrap()
}

#[test]
fn two_requests_at_once_each_show_the_answer_of_their_own_host() {
    let server = server(FIXTURE);
    let both = Barrier::new(2);
    std::thread::scope(|scope| {
        for (id, title) in [("7", "Lamp"), ("8", "Chair")] {
            let (server, both) = (&server, &both);
            scope.spawn(move || {
                let titles = BTreeMap::from([(id, title)]);
                let url = format!("/details/{id}");
                let page = render_public(server, &url, LIMITS, no_get, |ask| {
                    both.wait();
                    assert_eq!((ask.source, ask.resource), ("lookup", "item"));
                    Ok(json!({"title": titles[ask.args[0].as_str().unwrap()]}))
                })
                .unwrap();
                assert_eq!((page.status, &page.refusal), (200, &None));
                assert!(page.html.contains(&format!(">{title}</h1>")), "{page:?}");
                let body = json!({"title": title}).to_string();
                let sent = json!({"0": {format!("[\"{id}\"]"): {"status": 200, "body": body}}});
                assert_eq!(data(&page.html), sent);
                assert!(page.left_out.is_empty());
                let headers: BTreeMap<_, _> = page.headers().collect();
                assert_eq!(headers["Cache-Control"], "no-store");
            });
        }
    });
}

#[test]
fn the_document_holds_only_declared_fields_and_no_markup_of_an_answer() {
    let title = "</script><img src=x>";
    let page = ask(&server(FIXTURE), LIMITS, |_| {
        Ok(json!({"title": title, "owner": "the owner"}))
    });
    assert_eq!(page.status, 200, "{page:?}");
    assert!(!page.html.contains("the owner"));
    assert!(!page.html.contains("<img"));
    let body = data(&page.html)["0"]["[\"7\"]"]["body"].clone();
    assert_eq!(body, json!({"title": title}).to_string());
}

#[test]
fn a_misfit_or_a_failure_shows_as_a_failed_read_without_its_text() {
    let code = r#"text (match failure(item) { case some(f) => f.code, case none => "Answered" })"#;
    let told = server(&edit(&[(
        r#"text failed(item) ? "No answer" : "Answered""#,
        code,
    )]));
    let refused = |code: &str| {
        CallFailure::with_source_code(
            CallFailureKind::Unavailable,
            "at the vault",
            Some(code.into()),
        )
    };
    for (answer, code) in [
        (Ok(json!({"title": 7, "note": "the vault"})), "shape"),
        (Ok(json!({"name": "the vault"})), "shape"),
        (Ok(Json::Null), "shape"),
        (Err(refused("gone")), "gone"),
    ] {
        let page = ask(&told, LIMITS, |_| answer.clone());
        assert_eq!(page.status, 200, "{page:?}");
        assert!(page.html.contains(&format!(">{code}<")), "{page:?}");
        assert!(!page.html.contains("the vault"));
        let sent = data(&page.html)["0"]["[\"7\"]"].clone();
        assert_eq!((&sent["code"], sent.get("body")), (&json!(code), None));
    }
    let unhandled = edit(&[(r#"failed(item) ? "No answer" : "Answered""#, "\"Shown\"")]);
    let page = ask(&server(&unhandled), LIMITS, |_| Err(refused("gone")));
    assert_eq!(page.status, 502);
}

#[test]
fn a_read_of_the_host_counts_against_every_limit() {
    let server = server(FIXTURE);
    let answer = |_: Ask<'_>| Ok(json!({"title": "Lamp"}));
    let size = json!({"title": "Lamp"}).to_string().len();
    for (limits, status) in [
        (LIMITS, 200),
        (
            Limits {
                reply_bytes: size,
                ..LIMITS
            },
            200,
        ),
        (
            Limits {
                reply_bytes: size - 1,
                ..LIMITS
            },
            502,
        ),
        (
            Limits {
                total_bytes: size - 1,
                ..LIMITS
            },
            502,
        ),
        (
            Limits {
                requests: 0,
                ..LIMITS
            },
            502,
        ),
        (Limits { waves: 0, ..LIMITS }, 502),
    ] {
        assert_eq!(ask(&server, limits, answer).status, status);
    }
    let long = ask(&server, LIMITS, |_| {
        Ok(json!({"title": "x".repeat(600_000)}))
    });
    assert_eq!(long.status, 200);
    assert_eq!(long.left_out, BTreeSet::from(["item".to_owned()]));
    assert!(long.html.len() < 600_000);
}

#[test]
fn a_late_answer_fails_the_read_and_a_late_page_is_not_sent() {
    let server = server(FIXTURE);
    let start = Instant::now();
    for (render_timeout, status) in [(LIMITS.render_timeout, 200), (LIMITS.fetch_timeout, 504)] {
        let clock = Mutex::new(start);
        let resolve = |ask: Ask<'_>| {
            *clock.lock().unwrap() = ask.deadline;
            Ok(json!({"title": "Late"}))
        };
        let limits = Limits {
            render_timeout,
            ..LIMITS
        };
        let now = || *clock.lock().unwrap();
        let page = server
            .respond("/details/7", limits, no_get, Some(&resolve), now, true)
            .unwrap();
        assert_eq!(page.status, status, "{page:?}");
        assert!(!page.html.contains("Late"));
        assert_eq!(page.html.contains("No answer"), status == 200);
    }
}

/// The browser asks for `price` and for the GET that depends on it. The server never does.
#[test]
fn a_source_that_the_host_does_not_name_stays_with_the_browser() {
    let source = edit(&[
        (
            "component App:",
            "type Size = {\n  width: number,\n  unit: string,\n  note: string?,\n}\ntype Stock = {\n  left: number,\n}\nsource stock(price: number) -> Stock:\n  url \"https://shop.example/api/{price}\"\ncomponent App:",
        ),
        (
            "  action again",
            "  resource cost = price(route.params.id, Size(width=2, unit=\"cm\", note=none)) when open as shape number\n  resource shelf = stock(cost) when open && current(cost) as shape Stock else empty()\n  action again",
        ),
        (
            "        SaveButton()",
            "        text `${cost} ${shelf.left}`\n        SaveButton()",
        ),
    ]);
    // Without its gate the GET is due before its argument has arrived.
    let early = source.replacen(" && current(cost)", "", 1);
    let page = ask(&server(&early), LIMITS, |ask| {
        assert_eq!(ask.source, "lookup");
        Ok(json!({"title": "Lamp"}))
    });
    assert_eq!((page.status, &page.refusal), (200, &None));
    assert!(page.html.contains(">Lamp</h1>"));
    let rest = BTreeSet::from(["cost".to_owned(), "shelf".to_owned()]);
    assert_eq!(page.left_out, rest);

    let both = prepared(&source, APP, &["lookup", "price"]).unwrap();
    let page = render_public(
        &both,
        "/details/7",
        LIMITS,
        |get| {
            assert_eq!(get.url, "https://shop.example/api/40.5");
            Ok(Upstream {
                status: 200,
                headers: vec![],
                body: Cursor::new(b"{\"left\":3}".to_vec()),
            })
        },
        |ask| match ask.source {
            "lookup" => Ok(json!({"title": "Lamp"})),
            _ => {
                assert_eq!(ask.args[1], json!({"width": 2, "unit": "cm", "note": null}));
                Ok(json!(40.5))
            }
        },
    )
    .unwrap();
    assert_eq!((page.status, page.left_out.len()), (200, 0), "{page:?}");
    assert!(page.html.contains(">40.5 3<"), "{page:?}");
}

#[test]
fn a_page_without_a_host_for_its_source_leaves_the_read_to_the_browser() {
    for public in [&[][..], &["lookup"]] {
        let server = prepared(FIXTURE, APP, public).unwrap();
        let page = render_interactive(&server, "/details/7", LIMITS, |_| {
            Err::<Upstream<io::Empty>, _>(io::ErrorKind::Unsupported.into())
        })
        .unwrap();
        assert_eq!((page.status, &page.refusal), (200, &None));
        assert_eq!(page.left_out, BTreeSet::from(["item".to_owned()]));
        assert!(page.html.contains("></h1>"), "{page:?}");
    }
}

#[test]
fn a_guard_that_reads_a_public_source_keeps_the_published_page() {
    let guarded = edit(&[
        (
            "render=request\n",
            "render=request:\n      when allowed else redirect list\n",
        ),
        (
            "  resource item",
            "  resource allowed = access() as shape bool else empty()\n  resource item",
        ),
    ]);
    let app = format!("{APP}export async function access(): Promise<boolean> {{ return true; }}\n");
    let server = prepared(&guarded, &app, &["lookup", "access"]).unwrap();
    let page = render_public(&server, "/details/7", LIMITS, no_get, |_| {
        panic!("the browser asks its guard")
    });
    assert!(page.is_none());
}

#[test]
fn preparation_refuses_a_name_that_a_host_cannot_answer() {
    let refusal = |source: &str, name| prepared(source, APP, &[name]).err().unwrap();
    assert!(refusal(FIXTURE, "price").contains("No resource reads the public source price()"));
    let http = edit(&[
        ("component App:", "source lookup(id: string) -> Detail:\n  url \"https://shop.example/api/{id}\"\ncomponent App:"),
    ]);
    assert!(refusal(&http, "lookup").contains("only a function of app.ts"));
    let paged = edit(&[
        ("  title: string,", "  title: string,\n  next: string?,"),
        (
            "lookup(route.params.id) when open as shape Detail else empty()",
            "lookup(cursor ?? route.params.id)\n    pages cursor: string\n    next page => page.next\n    limit 3\n    when open\n    as shape Detail",
        ),
        ("text item.title", "text item.map(page => page.title).join(\" \")"),
    ]);
    let app = APP.replace("{title: string}", "{title: string, next: string | null}");
    let app = app.replace("${id}`", "${id}`, next: null");
    let error = prepared(&paged, &app, &["lookup"]).err().unwrap();
    assert!(error.contains("the pages of lookup()"), "{error}");
    let live = edit(&[("render=build", "render=client")]);
    let shared = r#"{"name":"Shared","app":{"id":"dev.exact.web.shared","name":"Shared"},"dataActor":{"scope":"session-reset","sources":["lookup"]}}"#;
    let error = prepared_with(shared, &live, APP, &["lookup"])
        .err()
        .unwrap();
    assert!(error.contains("only a function of app.ts"), "{error}");
}
