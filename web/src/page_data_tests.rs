use crate::regressions_tests::fixture;
use serde_json::json;

/// A site of two built pages. The first shows `home`, and the second only a link back.
fn site(sources: &str, data: &str, home: &str) -> String {
    format!(
        r#"type Post = {{ id: number, title: string }}
{sources}routes nav:
  home "/" render=build
  about "/about" render=build
component App:
{data}  view:
    main:
      if top(nav).name == "home":
        column:
          h1 "Home"
          link "About" href="/about"
{home}      else:
        column:
          h1 "About"
          link "Home" href="/"
"#
    )
}

const POSTS: &str = "source posts() -> Post[]:\n  url \"https://api.example/posts\"\n";
const LATEST: &str = "  resource latest = posts() as shape Post[] else empty()\n";
const ROWS: &str = "          for p in latest key=p.id:\n            text p.title\n";
const STREAM: &str = "source changes() -> Post:\n  origin serving\n  url \"/changes\"\n";
const RECORD: &str = "  state titles: string[] = []
  resource change = changes() as shape Post else empty()
  action record:
    titles = titles.concat([change.title])
";
const TITLES: &str = "          for title in titles key=title:\n            text title\n";

fn published(source: &str) -> (tempfile::TempDir, crate::Build, exact_diag::Envelope) {
    let (temp, mut request) = fixture(source);
    request.development = false;
    if source.contains("changes()") {
        let manifest = request.app.join("app.json");
        let mut app: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
        app["event_streams"] = json!({"change": {"on_event": "record", "idle_ms": 60000}});
        std::fs::write(manifest, app.to_string()).unwrap();
    }
    let envelope = crate::build_unmeasured(&request);
    (temp, request, envelope)
}

#[test]
fn a_page_without_live_data_keeps_its_bytes() {
    let pages = |source: &str| {
        let (_temp, request, envelope) = published(source);
        assert_eq!(envelope.exit_code, 0, "{source}\n{:?}", envelope.findings);
        ["index.html", "about/index.html"]
            .map(|file| std::fs::read_to_string(request.out.join(file)).unwrap())
    };
    // The keys of the elements follow their place in the whole app.
    let unkeyed = |html: &str| {
        let mut parts = html.split(" data-k=\"n");
        let first = parts.next().unwrap().to_owned();
        parts.fold(first, |html, part| html + part.split_once('"').unwrap().1)
    };
    let [_, plain] = pages(&site("", "", ""));
    assert!(!plain.contains("<script"));

    let send = "source add(title: string) -> number:
  method \"POST\"
  url \"https://api.example/posts\"
  body \"json\"
";
    let press = "  state sent = 0
  mutation added as shape number refreshes latest
  action press:
    sent = sent + 1
    send added = add(\"Third\")
  action again:
    sent = sent + 1
    refresh latest
";
    let buttons = "          button \"Add\" press=press\n          button \"Again\" press=again\n";
    let list = "          list virtualized=true height=300 estimated-item-height=40:
            for p in latest key=p.id:
              text p.title height=40
";
    for source in [
        site(POSTS, LATEST, ROWS),
        site(
            &format!("{POSTS}{send}"),
            &format!("{LATEST}{press}"),
            &format!("{ROWS}{buttons}"),
        ),
        site(POSTS, LATEST, list),
        site(STREAM, RECORD, TITLES),
    ] {
        let [home, about] = pages(&source);
        assert!(home.contains("<script"), "{source}");
        assert_eq!(unkeyed(&about), unkeyed(&plain), "{source}");
    }
}

#[test]
fn a_page_reads_only_its_own_resources() {
    let source = site(
        &format!("{POSTS}source count() -> number:\n  url \"https://api.example/count\"\n"),
        &format!("{LATEST}  resource total = count() as shape number else empty()\n"),
        ROWS,
    )
    .replace("h1 \"About\"", "text `${total}`");
    let (_temp, request, envelope) = published(&source);
    assert_eq!(envelope.exit_code, 0, "{:?}", envelope.findings);
    for (file, own, other) in [
        ("index.html", "example/posts", "example/count"),
        ("about/index.html", "example/count", "example/posts"),
    ] {
        let html = std::fs::read_to_string(request.out.join(file)).unwrap();
        assert!(
            html.contains(own) && !html.contains(other),
            "{file}: {html}"
        );
    }
}

#[test]
fn a_refusal_names_the_line_of_the_resource() {
    let saved = "source saved() -> Post[]:\n  url \"https://api.example/saved\"\n";
    let routed = site(STREAM, RECORD, TITLES)
        .replace("\"/about\" render=build", "\"/about/:id\"")
        .replace("href=\"/about\"", "href=\"/about/1\"");
    let placeholder = site(
        &format!("{POSTS}{saved}"),
        &LATEST.replace("empty()", "saved()"),
        ROWS,
    );
    for (source, resource, why) in [
        (routed, "resource change", "The event stream `change`"),
        (
            placeholder,
            "resource latest",
            "use a constant else empty value",
        ),
    ] {
        let (_temp, _, envelope) = published(&source);
        let finding = &envelope.findings[0];
        assert!(finding.message.contains(why), "{finding:?}");
        let line = source
            .lines()
            .position(|line| line.contains(resource))
            .unwrap()
            + 1;
        assert_eq!(
            finding.range.as_ref().unwrap().line as usize,
            line,
            "{finding:?}"
        );
    }
}
