//! `skip invalid`, the mark of a list that leaves out what it cannot read (LLP 1016.005 D1).
use crate::diagnostics::App;

const SOURCE: &str = r#"type Post = { id: string, tags: string[]? skip invalid = none }
type Page = { cursor: string?, feed: Post[20] skip invalid }

source page() -> Page:
  url "https://a.test/page"

source posts() -> Post[] skip invalid:
  url "https://a.test/posts"

component App:
  resource page = page() as shape Page
  resource posts = posts() as shape Post[]
  view:
    column:
      for p in page.feed key=p.id:
        text p.id
      for p in posts key=p.id:
        text p.id
"#;

/// The marked fields and answers of a plan, by name.
fn marked(plan: &exact_plan::Plan) -> Vec<String> {
    let mut names = Vec::new();
    for row in plan.types.iter().filter(|row| !row.fields.is_empty()) {
        for field in row.fields.iter().filter(|&field| plan.skips_field(field)) {
            let field = plan.str(plan.field(field).name);
            names.push(format!("{}.{field}", plan.str(row.name)));
        }
    }
    let answers = plan.sources.iter().filter(|row| plan.skips_answer(row));
    names.extend(answers.map(|row| plan.str(row.name).to_owned()));
    names.sort();
    names
}

#[test]
fn the_mark_goes_on_a_field_or_on_an_answer() {
    let plan = contract::compile(SOURCE).unwrap();
    assert_eq!(marked(&plan), ["Page.feed", "Post.tags", "posts"]);
    let bytes = plan.encode();
    assert_eq!(
        marked(&exact_plan::Plan::decode(&bytes).unwrap()),
        marked(&plan)
    );
    let strict = contract::compile(&SOURCE.replace(" skip invalid", "")).unwrap();
    assert!(!strict.has_skipped_lists());
    // Only the same line takes the mark, so a field can have its name.
    let field = SOURCE.replace(", feed:", ", old: Post[]\n  skip: number, feed:");
    assert_eq!(marked(&contract::compile(&field).unwrap()).len(), 3);
    let disabled = SOURCE.replace(", feed:", ", /- old: Post[] skip invalid, feed:");
    assert_eq!(marked(&contract::compile(&disabled).unwrap()).len(), 3);
}

#[test]
fn an_endpoint_of_an_api_takes_the_mark() {
    let source = r#"type Post = { id: string }
api feed:
  url "https://a.test"
  source posts() -> Post[] skip invalid:
    get "/posts"
component App:
  resource posts = feed.posts()
  view:
    text posts.length.toString()
"#;
    assert_eq!(marked(&contract::compile(source).unwrap()), ["feed__posts"]);
}

#[test]
fn an_imported_type_keeps_its_mark() {
    let app = App::new();
    app.write(
        "types.contract",
        "type Post = { id: string }\ntype Page = { feed: Post[] skip invalid }\n",
    );
    let path = app.write(
        "app.contract",
        r#"use Page as Answer from "./types.contract"
type Page = { feed: string[] }
source page() -> Answer:
  url "https://a.test/page"
source other() -> Page:
  url "https://a.test/other"
component App:
  resource page = page() as shape Answer
  resource other = other() as shape Page
  view:
    text "{page.feed.length} {other.feed.length}"
"#,
    );
    let plan = contract::compile_path(&path).unwrap();
    let names = marked(&plan);
    assert_eq!(names.len(), 1, "{names:?}");
    assert_ne!(names, ["Page.feed"], "the mark went to the other type");
}

#[test]
fn the_formatter_keeps_the_mark() {
    let formatted = contract_syntax::fmt::format_canonical(SOURCE).unwrap();
    assert_eq!(formatted.matches(" skip invalid").count(), 3, "{formatted}");
    let again = contract_syntax::fmt::format_canonical(&formatted).unwrap();
    assert_eq!(again, formatted);
    assert_eq!(marked(&contract::compile(&formatted).unwrap()).len(), 3);
}

#[test]
fn only_a_list_takes_the_mark() {
    for (from, to) in [
        ("id: string,", "id: string skip invalid,"),
        ("cursor: string?,", "cursor: string? skip invalid,"),
        ("-> Page:", "-> Page skip invalid:"),
    ] {
        let error = contract::compile(&SOURCE.replace(from, to)).unwrap_err();
        assert_eq!(error.id, "syntax-skip-invalid", "{to}");
        assert!(error.message.contains("`Post[] skip invalid`"), "{to}");
    }
    // The default comes last, and a state is no answer.
    let late = SOURCE.replace("skip invalid = none", "= none skip invalid");
    assert!(contract::compile(&late).is_err());
    let state = SOURCE.replace("  view:", "  state a: string[] skip invalid = []\n  view:");
    assert!(contract::compile(&state).is_err());
}
