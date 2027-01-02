use exact_static_web::{build, Build};
use std::fs;

const HEAD: &str = "type Block = { id: number, body: string, visible: bool }\ntype Document = { blocks: Block[] }\ncomponent Reader:\n";
const DOC: &str = "  resource doc = document() as shape Document\n";
const MARKDOWN: &str = "          text block.body markup=\"markdown\"\n";
const FIX: &str = "; read the list field of a `data` file or an ungated baked resource directly, or use constant Markdown";
const IN_BROWSER: &str = "Row Markdown reads `doc`, whose answer arrives in the browser";
const LIVE: &str = "set `\"web_live_markdown\": true` in app.json";

fn refuses(program: &str, cause: &str) {
    refuses_markup(program, &format!("Row Markdown {cause}{FIX}"));
}

fn refuses_markup(program: &str, message: &str) {
    let app = tempfile::tempdir().unwrap();
    fs::write(
        app.path().join("app.json"),
        include_str!("../../apps/hello/app.json"),
    )
    .unwrap();
    fs::write(app.path().join("app.contract"), program).unwrap();
    for development in [false, true] {
        let out = app.path().join(if development {
            "development"
        } else {
            "release"
        });
        let result = build(&Build {
            app: app.path().into(),
            out: out.clone(),
            development,
            fragment: None,
        });
        assert_eq!(result.exit_code, 1, "{:?}", result.findings);
        assert_eq!(result.findings.len(), 1, "{:?}", result.findings);
        let finding = &result.findings[0];
        assert_eq!(finding.id, "web.static-required", "{finding:?}");
        assert_eq!(finding.message, message);
        let range = finding.range.as_ref().unwrap();
        let line = program
            .lines()
            .position(|line| line.contains("markup="))
            .unwrap();
        let row = program.lines().nth(line).unwrap();
        let start = program
            .lines()
            .take(line)
            .map(|line| line.len() + 1)
            .sum::<usize>();
        let file = app.path().file_name().unwrap().to_string_lossy();
        assert_eq!(
            *range,
            exact_diag::Range::in_text(
                format!("{file}/app.contract"),
                program,
                start + row.len() - row.trim_start().len(),
                start + row.len(),
            )
        );
        assert!(!out.exists());
    }
}

#[test]
fn a_row_dependent_markup_mode_explains_how_to_use_fixed_modes() {
    const ROW: &str = "text entry.body markup=(entry.formatted ? \"markdown\" : \"none\")";
    let entry = "type Entry = { id: number, body: string, formatted: bool }\n";
    let view = "  view:\n    column:\n      for entry in";
    let message = concat!(
        "The web needs literal `markup=\"markdown\"` on the Markdown element. ",
        "Use separate `if` branches and omit `markup` in the plain text branch. ",
        "In a list row, the branches need a live resource and ",
        "`\"web_live_markdown\": true` in app.json."
    );
    let state = format!("{entry}component Reader:\n  state entries: Entry[] = [Entry(id=1, body=\"**Answer**\", formatted=true)]\n{view} entries key=entry.id:\n        {ROW}\n");
    refuses_markup(&state, message);

    let live = format!("{entry}type Reply = {{ entries: Entry[] }}\nsource chat() -> Reply:\n  url \"https://reader.example/chat\"\n  live\ncomponent Reader:\n  resource reply = chat() as shape Reply\n{view} reply.entries key=entry.id:\n        ");
    refuses_markup(&format!("{live}{ROW}\n"), message);

    // The spelling that the message gives.
    let app = tempfile::tempdir().unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../apps/hello/app.json")).unwrap();
    manifest["web_live_markdown"] = true.into();
    fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
    fs::write(
        app.path().join("app.contract"),
        format!("{live}if entry.formatted:\n          text entry.body markup=\"markdown\"\n        else:\n          text entry.body\n"),
    )
    .unwrap();
    let result = build(&Build {
        app: app.path().into(),
        out: app.path().join("out"),
        development: false,
        fragment: None,
    });
    assert_eq!(result.exit_code, 0, "{:?}", result.findings);
}

fn refuses_bound_motion(name: &str) {
    let row = format!("{} {name}=block.body", MARKDOWN.trim_end());
    refuses(
            &format!("{HEAD}{DOC}  view:\n    main:\n      column:\n        for block in doc.blocks key=block.id:\n{row}\n"),
            "row has a bound property; give the Markdown text constant properties",
        );
}

#[test]
fn ignored_motion_exit_keeps_the_markdown_row_refusal() {
    refuses_bound_motion("-exact-exit-animation");
}

#[test]
fn ignored_motion_layout_keeps_the_markdown_row_refusal() {
    refuses_bound_motion("-exact-layout-transition");
}

#[test]
fn row_markdown_refuses_other_row_content() {
    for (row, cause) in [
        (
            format!("{MARKDOWN}          text \"Another node\"\n"),
            "row has a second node; put it outside the Markdown loop",
        ),
        (
            format!("          if block.visible:\n  {MARKDOWN}"),
            "row has a guard; put the guard outside the Markdown loop",
        ),
        (
            MARKDOWN.replace(
                "markup=\"markdown\"",
                "markup=\"markdown\" testId=block.body",
            ),
            "row has a bound property; give the Markdown text constant properties",
        ),
        (
            MARKDOWN.replace(
                "markup=\"markdown\"",
                "markup=\"markdown\" role=\"button\" press=tap",
            ),
            "row has a handler; attach the handler outside the Markdown loop",
        ),
        (
            MARKDOWN.replace(
                "markup=\"markdown\"",
                "markup=\"markdown\" atoms=\"person\" atomFaces=[] atompress=open",
            ),
            "row has `atompress`, which needs `\"web_live_markdown\": true` in app.json",
        ),
    ] {
        refuses(
            &format!("atom person link=\"ref:\"\n{HEAD}{DOC}  state tapped = false\n  action tap:\n    tapped = true\n  action open(event: AtomEvent):\n    tapped = event.href == \"\"\n  view:\n    main:\n      column:\n        for block in doc.blocks key=block.id:\n{row}"),
            cause,
        );
    }
}

#[test]
fn row_markdown_requires_a_row_key_field() {
    refuses(
        &format!("{HEAD}{DOC}  view:\n    main:\n      column:\n        for block in doc.blocks key=1000 - block.id:\n{MARKDOWN}"),
        "key is not a row field path; use a field of the Markdown row as the key",
    );
}

#[test]
fn row_markdown_names_a_component_derive() {
    let component = "component Blocks:\n  props:\n    answer: Document\n  derive local = answer\n  view:\n    column:\n      for block in local.blocks key=block.id:\n        text block.body markup=\"markdown\"\n";
    refuses(
        &format!("{HEAD}{DOC}  view:\n    main:\n      Blocks(answer=doc)\n{component}"),
        "list comes from derive local",
    );
}

#[test]
fn row_markdown_names_the_condition_that_refuses_publication() {
    let ordinary = "  view:\n    main:\n      column:\n";
    let row = |subject: &str| format!("        for block in {subject} key=block.id:\n{MARKDOWN}");
    for (declaration, subject, cause) in [
        (
            "  state blocks: Block[] = []\n",
            "blocks",
            "list comes from state",
        ),
        (
            "  derive blocks = [Block(id=1, body=\"read\", visible=true)]\n",
            "blocks",
            "list comes from derive blocks",
        ),
        (
            DOC,
            "doc.blocks.filter(b => b.visible)",
            "list passes through a filter",
        ),
        (DOC, "doc.blocks.map(b => b)", "list uses a call"),
        (
            "  resource doc = document() when false as shape Document\n",
            "doc.blocks",
            "resource has a gate",
        ),
    ] {
        refuses(
            &format!("{HEAD}{declaration}{ordinary}{}", row(subject)),
            cause,
        );
    }
    let fetched = "source document() -> Document:\n  url \"https://reader.example/doc\"\n";
    refuses_markup(
        &format!("{fetched}{HEAD}{DOC}{ordinary}{}", row("doc.blocks")),
        &format!("{IN_BROWSER}; {LIVE}"),
    );
    refuses(
        &format!("{HEAD}{DOC}  view:\n    list virtualized=true estimated-item-height=20 height=100:\n      for block in doc.blocks key=block.id:\n        text block.body markup=\"markdown\"\n"),
        "list is windowed",
    );
    refuses(
        &format!("{HEAD}{DOC}{ordinary}        for block in doc.blocks key=block.id:\n          text `${{block.body}}!` markup=\"markdown\"\n"),
        "text is not a row field path",
    );
    refuses(
        &format!("{HEAD}{DOC}{ordinary}        match some(doc):\n          case some(answer):\n            for block in answer.blocks key=block.id:\n              text block.body markup=\"markdown\"\n          case none:\n            text \"Empty\"\n"),
        "list comes from a match binding",
    );
    let component = "component Blocks:\n  props:\n    answer: Document\n  view:\n    column:\n      for block in answer.blocks key=block.id:\n        text block.body markup=\"markdown\"\n";
    refuses(
        &format!("{HEAD}{DOC}  view:\n    main:\n      Blocks(answer=doc)\n{component}"),
        "list comes from a component property",
    );
    refuses(
        &format!("{HEAD}{DOC}  view:\n    main:\n      for outer in doc.blocks key=outer.id:\n        column:\n          for block in doc.blocks key=block.id:\n            text block.body markup=\"markdown\"\n"),
        "list is nested in another loop",
    );
}

const ROWS: &str = "for block in doc.blocks key=block.id:";

/// A tab app whose root reads the document, which the `read` tab shows.
fn tabs(read: &str, hidden: &str) -> String {
    let head = HEAD.replace("component Reader:\n", "");
    format!(
        "routes nav:\n  tab home \"/\"\n  tab read \"/read\"{read}\n\n{head}\ncomponent App:\n{DOC}  view:\n    main{hidden}:\n      for t in nav.tabs key=t.name:\n        column:\n          for entry in t.stack key=entry.id:\n            if entry.name == \"read\":\n              column:\n                {ROWS}\n                  text block.body markup=\"markdown\"\n            else:\n              text \"Home\"\n"
    )
}

/// A routed app whose page component reads the document itself.
fn page_component() -> String {
    let head = HEAD.replace("component Reader:\n", "");
    format!(
        "routes nav:\n  home \"/\" Home\n\n{head}\ncomponent App:\n  view:\n    main:\n      outlet\n\ncomponent Home:\n{DOC}  view:\n    column:\n      {ROWS}\n        text block.body markup=\"markdown\"\n"
    )
}

struct App(tempfile::TempDir);

impl App {
    fn new(program: &str, live: bool, file: (&str, &str)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../apps/hello/app.json")).unwrap();
        manifest["web_live_markdown"] = live.into();
        fs::write(dir.path().join("app.json"), manifest.to_string()).unwrap();
        fs::write(dir.path().join("app.contract"), program).unwrap();
        fs::write(dir.path().join(file.0), file.1).unwrap();
        Self(dir)
    }

    fn options(&self) -> Build {
        Build {
            app: self.0.path().into(),
            out: self.0.path().join("out"),
            development: false,
            fragment: None,
        }
    }

    fn refusals(&self) -> Vec<String> {
        let found = exact_static_web::check(&self.options());
        found.into_iter().map(|finding| finding.message).collect()
    }

    fn publish(&self, page: &str) -> String {
        let result = build(&self.options());
        assert_eq!(result.exit_code, 0, "{:?}", result.findings);
        fs::read_to_string(self.0.path().join("out").join(page)).unwrap()
    }
}

const RUST: (&str, &str) = (
    "app.rs",
    r#"use exact_app::Error;
use exact_types::{Block, Document};
exact_app::export!(Reader: document);
#[derive(Default)]
struct Reader;
impl Reader {
    async fn document(&self) -> Result<Document, Error> {
        let body = "**Bold** words".into();
        Ok(Document { blocks: vec![Block { id: 1.0, body, visible: true }] })
    }
}
"#,
);
const TYPESCRIPT: (&str, &str) = (
    "app.ts",
    "export function document() { return { blocks: [{ id: 1, body: \"**Bold** words\", visible: true }] } }\n",
);

#[test]
fn an_unbaked_answer_is_refused_with_the_changes_that_publish_it() {
    let fixed = "write `render=build` on the route that shows it if the answer never changes";
    // One build also names what else the page needs.
    let hidden = App::new(&tabs("", " system-bars-hidden=true"), false, RUST).refusals();
    assert_eq!(hidden.len(), 2, "{hidden:?}");
    assert_eq!(hidden[0], format!("{IN_BROWSER}; {LIVE}, or {fixed}"));
    assert!(hidden[1].contains("systemBarsHidden"), "{hidden:?}");
    let html = App::new(&tabs(" render=build", ""), false, RUST).publish("index.html");
    assert!(!html.contains("**Bold**"), "{html}");

    // The build machine does not run app.ts, so only the live reader helps.
    for program in [tabs("", ""), page_component()] {
        let refusals = App::new(&program, false, TYPESCRIPT).refusals();
        assert_eq!(refusals, [format!("{IN_BROWSER}; {LIVE}")]);
        App::new(&program, true, TYPESCRIPT).publish("index.html");
    }
}

#[test]
fn rows_of_a_data_file_are_published_without_a_reader() {
    let file = r#"{"blocks":[{"id":1,"body":"**Bold** words","visible":true}]}"#;
    let (types, _) = HEAD.split_once("component").unwrap();
    let html = App::new(
        &format!("{types}data doc: Document from \"./doc.json\"\n\ncomponent Reader:\n  view:\n    column:\n      {ROWS}\n        text block.body markup=\"markdown\"\n"),
        false,
        ("doc.json", file),
    )
    .publish("index.html");
    assert!(html.contains("Bold</"), "{html}");
    assert!(!html.contains("**") && !html.contains("<script"), "{html}");
}
