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
        let server = request::prepare(&app).unwrap_or_else(|errors| panic!("{errors:?}"));
        for (page, value, left_out) in [
            ("answered", "Lamp 7", 0),
            ("text", TEXT, 0),
            ("long", long.as_str(), 1),
            ("failed", "Lamp 7", 0),
        ] {
            let answer = request::render_interactive(&server, "/products/7", LIMITS, |get| {
                Ok(request::Upstream {
                    status: if page == "failed" && get.url.contains("/stock/") {
                        503
                    } else {
                        200
                    },
                    headers: vec![],
                    body: Cursor::new(body(get.url, value).into_bytes()),
                })
            })
            .unwrap();
            assert_eq!((answer.status, &answer.refusal), (200, &None));
            assert_eq!(answer.left_out.len(), left_out);
            fs::write(out.join(format!("{name}-{page}.html")), answer.html).unwrap();
        }
    }
}
