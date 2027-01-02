//! How many documents a draft prints before the build knows whether it becomes the site.
use super::*;
use crate::census_tests::Draft;

/// Three pages for each view but the first.
const PAGES: usize = 1 + 3 * 7;

const HELD: &str = "component Held(label: string):
  state held = false
  action hold:
    held = !held
  view:
    button label press=hold opacity=(held ? 0.5 : 1)
";

/// A shell of eight routes with 22 documents. Each view but the first has `rows` lines, and
/// `reads` gives a page a request of its own, so that its document has a script of its own.
fn gallery(rows: usize, reads: bool) -> tempfile::TempDir {
    let app = local_routes(true, rows);
    let path = app.path().join("app.contract");
    let mut source = std::fs::read_to_string(&path).unwrap();
    for i in 1..8 {
        source = source.replace(
            &format!("  page{i} \"/page{i}\" render=client\n"),
            &format!("  page{i} \"/page{i}/:id\" render=client\n"),
        );
    }
    source = source.replace("visit(\"/page1\")", "visit(\"/page1/a\")");
    // The press leads from each view to the session, and from there to every other view.
    for i in 1..8 {
        let text = format!("        text \"Screen {i} row 0\"\n");
        source = source.replace(&text, &format!("{text}        Held(label=\"Hold {i}\")\n"));
    }
    if reads {
        source = format!("source rate(route: string) -> number:\n  url \"https://api.example/rate/{{route}}\"\n{source}")
            .replace(
                "  view:\n",
                "  resource total = rate(top(nav).name) when top(nav).name == \"page3\" as shape number else empty()\n  view:\n",
            )
            .replace("text \"Welcome\"", "text \"Welcome\"\n      text `${total}`");
    }
    source.push_str(HELD);
    std::fs::write(path, source).unwrap();
    let path = app.path().join("app.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let urls = (1..8).flat_map(|i| ["a", "b", "c"].map(|id| format!("/page{i}/{id}")));
    manifest["web_entries"] = urls.collect::<Vec<_>>().into();
    std::fs::write(path, manifest.to_string()).unwrap();
    app
}

type Files = BTreeMap<String, Vec<u8>>;

/// The files and the split of a build, and the documents that each dropped draft printed.
fn prepared(
    app: &Path,
    development: bool,
    threads: usize,
    work: PublicationWork,
) -> (Result<Files, Vec<String>>, bool, Vec<(usize, String)>) {
    let mut options = crate::tests::options(app, &app.join("site"));
    options.development = development;
    let mut census = Census::default();
    census.dev_split = development;
    census.publication_work = std::rc::Rc::new(PublicationWork {
        available_threads: Some(threads),
        ..work
    });
    let built = crate::prepare_recorded(&options, &mut census);
    let built = built.map_err(|found| found.iter().map(|d| d.message.clone()).collect());
    let split = built.as_ref().is_ok_and(|site| site.regions.is_some());
    let drafts = census.publication_work.drafts.take();
    (built.map(|site| site.files), split, drafts)
}

fn with(draft: Draft) -> PublicationWork {
    PublicationWork {
        draft,
        ..Default::default()
    }
}

#[test]
fn a_shell_without_a_large_view_prints_one_page_of_its_draft() {
    for development in [false, true] {
        for reads in [false, true] {
            // The lines of a view reach the least size of a module between these.
            for rows in [1, 9, 13, 48] {
                let app = gallery(rows, reads);
                let build = |draft| prepared(app.path(), development, 1, with(draft));
                let (files, split, drafts) = build(Draft::Judged);
                let (whole, splits, printed) = build(Draft::Whole);
                let case = format!("{rows} rows, development {development}, reads {reads}");
                assert!(files.is_ok(), "{case}: {files:?}");
                assert!(files == whole && split == splits, "{case}");
                let documents =
                    |drafts: &[(usize, String)]| drafts.iter().map(|(n, _)| *n).collect::<Vec<_>>();
                let all = if splits { vec![] } else { vec![PAGES] };
                assert_eq!(documents(&printed), all, "{case}");
                match rows {
                    1 => assert_eq!(documents(&drafts), [1], "{case}"),
                    48 => assert!(split && drafts.is_empty(), "{case}"),
                    _ => {}
                }
                // The seed that drops every draft loses the views of a shell that splits.
                let (wrong, _, drafts) = build(Draft::Refused);
                assert_eq!(wrong == whole, !splits, "{case}");
                assert_eq!(documents(&drafts), [1], "{case}");
            }
        }
    }
}

/// Pages in literal regions.
fn literal() -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    let mut routes = String::from("routes nav:\n  p0 \"/\" render=build\n");
    let mut view = String::from(
        r#"component App:
  state count = 0
  action add:
    count = count + 1
  action follow(url: string):
    nav = go(nav, url)
  view:
    main navigationKey=`${top(nav).id}` navigate=follow:
      if top(nav).name == "p0":
        button press=add:
          text "Add"
        text `${count}`
"#,
    );
    for i in 1..33 {
        routes.push_str(&format!("  p{i} \"/p{i}\" render=build\n"));
        view.push_str(&format!(
            "      if top(nav).name == \"p{i}\":\n        text \"Page {i}\"\n"
        ));
    }
    std::fs::write(app.path().join("app.contract"), routes + &view).unwrap();
    let manifest = r#"{"app":{"id":"test.literal","name":"Literal"}}"#;
    std::fs::write(app.path().join("app.json"), manifest).unwrap();
    app
}

#[test]
fn a_refused_draft_ends_at_its_first_refusal() {
    let app = literal();
    let build = |threads, pages| {
        let work = PublicationWork {
            refuse_in_draft: pages,
            ..Default::default()
        };
        prepared(app.path(), false, threads, work)
    };
    let (files, split, drafts) = build(1, &[]);
    assert!(files.is_ok() && split && drafts.is_empty(), "{drafts:?}");

    let pages = &["/p12", "/p10", "/p30"];
    let (whole, split, drafts) = build(1, pages);
    assert!(!split);
    // The pages before it, and the one that is refused.
    let reason = "/p10 is refused (seed)";
    assert_eq!(drafts, [(11, reason.to_owned())]);
    let mut full = Census::default();
    let options = crate::tests::options(app.path(), &app.path().join("site"));
    let full = crate::prepare_for(
        &options,
        &mut full,
        None,
        ColdEntries::Full,
        crate::drawing::Transport::Worker,
        None,
        None,
        &mut Path::canonicalize,
    );
    assert!(whole.as_ref().unwrap() == &full.unwrap().files);
    for _ in 0..8 {
        let (files, _, drafts) = build(4, pages);
        assert!(files == whole);
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].1, reason);
    }
}

#[test]
fn a_refused_draft_keeps_its_warning() {
    let app = literal();
    let options = crate::tests::options(app.path(), &app.path().join("site"));
    let mut census = Census::default();
    census.publication_work = std::rc::Rc::new(PublicationWork {
        refuse_in_draft: &["/p3"],
        ..Default::default()
    });
    let site = crate::prepare_recorded(&options, &mut census).unwrap();
    let warnings: Vec<_> = site.warnings.iter().map(|d| d.message.as_str()).collect();
    let warning = "The full route session is published because the cold emission was refused. /p3 is refused (seed)";
    assert_eq!(warnings, [warning]);
}
