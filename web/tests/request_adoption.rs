//! Writes the pages that `request-adoption-browser.test.mjs` opens (LLP 1153.004 §8).
use exact_static_web::{build, request, Build};
use serde_json::json;
use std::{fs, io::Cursor, path::PathBuf, time::Duration};

const FIXTURE: &str = include_str!("request-adoption/app.contract");
const LIMITS: request::Limits = request::Limits {
    requests: 8,
    waves: 4,
    reply_bytes: 1 << 20,
    total_bytes: 1 << 22,
    fetch_timeout: Duration::from_secs(10),
    render_timeout: Duration::from_secs(30),
};
/// Text that would end the data or start a comment, and a line separator.
const TEXT: &str = "a</script><!--<script>\u{2028}b & \"c\" \\ d";

fn replace(source: &str, edits: &[(&str, &str)]) -> String {
    edits.iter().fold(source.to_owned(), |source, (from, to)| {
        assert_eq!(source.matches(from).count(), 1, "{from}");
        source.replacen(from, to, 1)
    })
}

const LIST: &str = r#"        for one in more key=one.name:
          text one.name testId=`more-${one.name}`
        text current(item) ? "current" : "stale" testId="current"
"#;
const GATE: &str = r#"source gate() -> Access:
  url "https://shop.example/api/access/now"
"#;

/// A keyed family, a reader of `current`, and a guard that waits for an answer.
fn guarded_list() -> String {
    let more =
        "  resource more = product(id) for id in (open ? [\"1\", \"2\"] : []) as shape Product\n";
    let access = "  resource access = gate() as shape Access else empty()\n";
    replace(
        FIXTURE,
        &[
            (
                "render=request\n",
                "render=request:\n      when access.open else redirect shop\n",
            ),
            (
                "type Stock",
                "type Access = {\n  open: bool,\n}\ntype Stock",
            ),
            ("source stock", &format!("{GATE}source stock")),
            ("  action again", &format!("{access}{more}  action again")),
            (
                "        SaveButton()\n",
                &format!("{LIST}        SaveButton()\n"),
            ),
        ],
    )
}

/// Enough view for a script that loads by itself.
fn lazy() -> String {
    let part = |i| {
        format!("        column gap=4:\n          text \"Part {i}\" font-size={}\n          text item.name\n", 12 + i % 5)
    };
    let parts: String = (0..360).map(part).collect();
    let back = "        link href=\"/\" testId=\"back\"";
    replace(&root_state(), &[(back, &format!("{parts}{back}"))])
}

/// A mutation, and a button on each page. The pages load what they share from files.
fn mutation(source: &str) -> String {
    let add = r#"source add(id: string) -> Cart:
  url "https://shop.example/api/cart/{id}"
  method "POST"
  body json
"#;
    let buy = "  state bag = 0
  mutation added as shape Cart then counted
  action buy:
    send added = add(route.params.id)
  action counted:
    match added:
      case some(cart):
        bag = cart.count
      case none:
        bag = bag
  state seen = 0
  action see:
    seen = seen + 1
";
    let button = "        text `No. ${route.params.id}` testId=\"id\"
        button press=buy testId=\"buy\":
          text `Bag ${bag}`
";
    let back = "        link href=\"/\" testId=\"back\"";
    let see = "        button press=see testId=\"see\":\n          text `Seen ${seen}`\n";
    let open = "        link href=\"/products/7\"";
    replace(
        source,
        &[
            (
                "type Stock",
                "type Cart = {\n  count: number,\n}\ntype Stock",
            ),
            ("source stock", &format!("{add}source stock")),
            ("  action follow", &format!("{buy}  action follow")),
            (back, &format!("{button}{back}")),
            (open, &format!("{see}{open}")),
        ],
    )
}

/// The metadata and the reason of a failure, which the page and the client both show.
fn told() -> String {
    let left = r#"text failed(shelf) ? "Ask in the shop" : `${shelf.left} left`"#;
    let why = r#"text (match failure(shelf) { case some(f) => `${f.code}:${f.reason}`, case none => `${shelf.left} left` })"#;
    let head = "      if open:\n        head title=item.name description=`About ${item.name}`\n";
    replace(FIXTURE, &[(left, why), ("      if open:\n", head)])
}

/// The browser stores the answer for its next visit.
fn kept() -> String {
    let item = "as shape Product else empty()";
    replace(FIXTURE, &[(item, &format!("{item} keep"))])
}

/// Enough view on the other route for a page to load that view by itself.
fn split() -> String {
    let rows: String = (0..90)
        .map(|i| format!("        text \"Offer {i}\"\n"))
        .collect();
    let open = "        link href=\"/products/7\"";
    replace(
        &mutation(&root_state()),
        &[
            (open, &format!("{rows}{open}")),
            ("      if open:", "      if top(nav).name == \"product\":"),
            ("      else:", "      if top(nav).name == \"shop\":"),
        ],
    )
}

/// The state of the root, which makes a session of another kind.
fn root_state() -> String {
    let source = replace(
        FIXTURE,
        &[
            ("  action again:\n    refresh item\n", "  state saved = false\n  action save:\n    saved = !saved\n"),
            ("        SaveButton()\n", "        button press=save testId=\"save\":\n          text saved ? \"Saved\" : \"Save\"\n"),
            ("        button press=again testId=\"again\":\n          text \"Refresh\"\n", ""),
        ],
    );
    source
        .split_once("\ncomponent SaveButton")
        .unwrap()
        .0
        .to_owned()
}

fn body(url: &str, name: &str) -> String {
    match url.rsplit('/').nth(1).unwrap() {
        "product" => json!({"name": if url.ends_with('7') { name } else { url.rsplit('/').next().unwrap() }, "price": 40}),
        "access" => json!({"open": true}),
        "stock" => json!({"left": 3}),
        other => panic!("unexpected request for {other}"),
    }
    .to_string()
}

#[test]
fn publish_request_adoption() {
    let temp = tempfile::tempdir().unwrap();
    let out = std::env::var_os("EXACT_REQUEST_ADOPTION_OUT")
        .map_or_else(|| temp.path().join("out"), PathBuf::from);
    let origin = std::env::var("EXACT_REQUEST_ADOPTION_ORIGIN");
    let origin = origin.unwrap_or_else(|_| "https://shop.example".into());
    let long = "long ".repeat(110_000);
    for (name, source) in [
        ("component", FIXTURE.to_owned()),
        ("root", root_state()),
        ("guarded", guarded_list()),
        ("lazy", lazy()),
        ("shared", mutation(FIXTURE)),
        ("split", split()),
        ("told", told()),
        ("kept", kept()),
        (
            "platform",
            include_str!("request-adoption/platform.contract").to_owned(),
        ),
    ] {
        let app = temp.path().join(name);
        fs::create_dir(&app).unwrap();
        let source = source.replace("https://shop.example", &origin);
        fs::write(app.join("app.contract"), source).unwrap();
        fs::write(
            app.join("app.json"),
            include_str!("request-adoption/app.json"),
        )
        .unwrap();
        let site = out.join(name);
        let built = build(&Build {
            app: app.clone(),
            out: site.clone(),
            development: false,
            fragment: None,
        });
        assert_eq!(built.exit_code, 0, "{built:?}");
        let files = matches!(name, "lazy" | "shared" | "split");
        assert_eq!(site.join("regions").is_dir(), files, "{name}");
        let server = request::prepare(&app).unwrap_or_else(|errors| panic!("{errors:?}"));
        for (page, value, left_out) in [
            ("answered", "Lamp 7", 0),
            ("text", TEXT, 0),
            ("long", long.as_str(), 1),
            ("failed", "Lamp 7", 0),
            ("broken", "Lamp 7", 0),
            ("wide", "Lamp 7", 0),
            ("private", "Lamp 7", 0),
            ("linked", "Lamp 7", 0),
            ("bare", "Lamp 7", 0),
        ] {
            let url = match page {
                "linked" => "/products/7?utm_source=mail",
                "bare" => "/products/7?",
                _ => "/products/7",
            };
            let answer = request::render_interactive(&server, url, LIMITS, |get| {
                let (status, body) = match page {
                    "failed" if get.url.contains("/stock/") => {
                        (503, json!({"reason": "Sold out"}).to_string())
                    }
                    "broken" if get.url.contains("/stock/") => {
                        (200, "<title>internal detail</title>".into())
                    }
                    "wide" if get.url.contains("/access/") => {
                        (200, json!({"open": true, "note": long}).to_string())
                    }
                    _ => (200, body(get.url, value)),
                };
                let headers = match page {
                    "private" => vec![("cache-control".into(), "no-store".into())],
                    _ => vec![],
                };
                Ok(request::Upstream {
                    status,
                    headers,
                    body: Cursor::new(body.into_bytes()),
                })
            })
            .unwrap();
            assert_eq!((answer.status, &answer.refusal), (200, &None));
            // The browser asks for the resource that depends on the window.
            assert_eq!(
                answer.left_out.len(),
                left_out + usize::from(name == "platform")
            );
            assert!(!answer.html.contains("internal detail"));
            fs::write(out.join(format!("{name}-{page}.html")), answer.html).unwrap();
        }
    }
}
