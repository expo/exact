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

    fn with_client_shell(self) -> Self {
        let path = self.0.path().join("app.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        manifest["web_routes"] = serde_json::json!({ "client_shell": true });
        fs::write(path, manifest.to_string()).unwrap();
        self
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
fn a_refusal_leaves_out_render_build_where_it_cannot_publish() {
    let live_only = [format!("{IN_BROWSER}; {LIVE}")];
    // A guarded route cannot use `render=build`, nor can one below it or one with a parameter.
    let guarded = |route: &str| {
        tabs("", "")
            .replace(
                "  tab read \"/read\"\n",
                &format!("{route}  login \"/login\"\n"),
            )
            .replace("  view:\n", "  state signedIn = false\n  view:\n")
    };
    let guard = "    when signedIn else redirect login\n";
    for route in [
        format!("  tab read \"/read\"\n{guard}"),
        format!("  tab box \"/box\":\n{guard}    read \"/read\"\n"),
        "  tab box \"/box\":\n    read \"/read/:id\"\n".to_owned(),
    ] {
        let refusals = App::new(&guarded(&route), false, RUST).refusals();
        assert_eq!(refusals, live_only, "{route}");
    }
    // A guard of another route does not matter.
    let other = guarded(&format!(
        "  tab read \"/read\"\n  tab box \"/box\"\n{guard}"
    ));
    let refusals = App::new(&other, false, RUST).refusals();
    assert!(refusals[0].contains("render=build"), "{refusals:?}");
    // Nor can a route whose page also reads an app.ts that calls the compiled code.
    let both = tabs("", "").replace(
        DOC,
        &format!("{DOC}  resource note = note() as shape Block\n"),
    );
    let both = both.replace("      for t in", "      text note.body\n      for t in");
    let app = App::new(&both, false, RUST);
    let twice = "export!(Reader: document; twice);\nfn twice(value: f64) -> f64 { value * 2.0 }";
    let rust = RUST.1.replace("export!(Reader: document);", twice);
    fs::write(app.0.path().join("app.rs"), rust).unwrap();
    let call = "import { twice } from \"exact:app\";\nexport function note() { return { id: 1, body: String(twice(2)), visible: true } }\n";
    fs::write(app.0.path().join("app.ts"), call).unwrap();
    assert_eq!(app.refusals(), live_only);
    let built = both.replace("read \"/read\"", "read \"/read\" render=build");
    fs::write(app.0.path().join("app.contract"), built).unwrap();
    let refusals = app.refusals();
    assert!(
        refusals[0].contains("renders at build time and reads `note`"),
        "{refusals:?}"
    );
    // An argument that an action writes is not known at build time.
    let changing = tabs("", "")
        .replace("document() as", "document(page) as")
        .replace(
            "  view:\n",
            "  state page = \"a\"\n  action turn:\n    page = \"b\"\n  view:\n",
        )
        .replace(
            "              text \"Home\"",
            "              button \"Turn\" press=turn",
        );
    let rust = RUST.1.replace("(&self)", "(&self, _page: String)");
    let refusals = App::new(&changing, false, ("app.rs", &rust)).refusals();
    assert_eq!(refusals, live_only);
}

#[test]
fn a_refusal_leaves_out_render_build_in_a_client_shell() {
    let refusals = |read: &str| {
        App::new(&tabs(read, ""), false, RUST)
            .with_client_shell()
            .refusals()
    };
    assert_eq!(refusals(""), [format!("{IN_BROWSER}; {LIVE}")]);
    assert_eq!(
        refusals(" render=build"),
        ["Cannot publish a single client shell"]
    );
}

/// The rows appear under `shown`, and a guard protects their route or none.
fn refusals_under(shown: &str, guarded: bool) -> Vec<String> {
    let guard = if guarded {
        "\n    when signedIn else redirect login\n  login \"/login\""
    } else {
        ""
    };
    let program = tabs(guard, "")
        .replace("if entry.name == \"read\":", shown)
        .replace("  view:\n", "  state signedIn = false\n  view:\n");
    App::new(&program, false, RUST).refusals()
}

#[test]
fn a_refusal_leaves_out_render_build_when_the_tab_of_the_rows_has_a_guard() {
    let shown = "if t.name == \"read\":";
    assert_eq!(
        refusals_under(shown, true),
        [format!("{IN_BROWSER}; {LIVE}")]
    );
    let open = refusals_under(shown, false);
    assert!(open[0].contains("render=build"), "{open:?}");
}

#[test]
fn a_refusal_leaves_out_render_build_when_a_compound_condition_hides_the_route() {
    let shown = "if entry.name == \"read\" && t.name == \"read\":";
    assert_eq!(
        refusals_under(shown, true),
        [format!("{IN_BROWSER}; {LIVE}")]
    );
    let open = refusals_under(shown, false);
    assert!(open[0].contains("render=build"), "{open:?}");
}

#[test]
fn a_page_components_resource_must_hold_the_list_in_a_field() {
    let program = page_component()
        .replace(
            "resource doc = document() as shape Document",
            "resource doc = blocks() as shape Block[]",
        )
        .replace(ROWS, "for block in doc key=block.id:");
    let script = "export function blocks() { return [{ id: 1, body: \"**Bold** words\", visible: true }] }\n";
    let refusals = App::new(&program, true, ("app.ts", script)).refusals();
    let cause = "list is not a direct resource field path";
    assert_eq!(refusals, [format!("Row Markdown {cause}{FIX}")]);
}

#[test]
fn a_page_without_a_live_reader_is_told_to_use_a_data_file() {
    let data =
        format!("{IN_BROWSER}; read the rows from a file with `data` or use constant Markdown");
    let (types, _) = HEAD.split_once("component").unwrap();
    let source = "source document() -> Document:\n  url \"https://reader.example/doc\"\n";
    let rows = format!("column:\n      {ROWS}\n        text block.body markup=\"markdown\"\n");
    let fragment = |extra: &str| {
        let program =
            format!("{source}{HEAD}{DOC}  state draft = \"\"\n  view:\n    {rows}{extra}");
        let app = App::new(&program, false, ("unused.txt", ""));
        let options = Build {
            fragment: Some("reader".into()),
            ..app.options()
        };
        let found = exact_static_web::check(&options).into_iter();
        found.map(|finding| finding.message).collect::<Vec<_>>()
    };
    assert_eq!(fragment(""), [data.clone()]);
    // The editor needs the live reader itself, so its own refusal stays.
    let editor = fragment("      textarea aria-label=\"Draft\" markup=\"markdown\" bind=draft\n");
    assert_eq!(editor.len(), 2, "{editor:?}");
    assert!(editor.contains(&data), "{editor:?}");
    let standalone = "Live replies require a standalone web entry";
    assert!(editor.iter().any(|why| why == standalone), "{editor:?}");

    // A site with a `pages=` route has no live reader on any page.
    let pages = |document: &str, resource: &str, hidden: &str| {
        format!("routes nav:\n  home \"/\"\n  doc \"/docs/:slug\" render=build pages=[\"one\"] Doc\n\n{types}{document}\ncomponent App:\n{resource}  view:\n    main{hidden}:\n      outlet\n      {ROWS}\n        text block.body markup=\"markdown\"\n\ncomponent Doc:\n  props:\n    slug: string\n  view:\n    text slug\n")
    };
    let none = ("unused.txt", "");
    let refusals = App::new(&pages(source, DOC, ""), true, none).refusals();
    assert_eq!(refusals, [data.clone()]);
    let hidden = pages(source, DOC, " system-bars-hidden=true");
    let refusals = App::new(&hidden, true, none).refusals();
    assert_eq!(refusals.len(), 2, "{refusals:?}");
    assert!(refusals.contains(&data), "{refusals:?}");
    assert!(
        refusals.iter().any(|why| why.contains("systemBarsHidden")),
        "{refusals:?}"
    );
    let file = (
        "doc.json",
        r#"{"blocks":[{"id":1,"body":"**Bold** words","visible":true}]}"#,
    );
    let fixed = pages("data doc: Document from \"./doc.json\"\n", "", "");
    let html = App::new(&fixed, false, file).publish("index.html");
    assert!(html.contains("Bold</") && !html.contains("**"), "{html}");
}

#[test]
fn rows_of_a_data_file_are_published_without_a_reader() {
    let list = r#"[{"id":1,"body":"**Bold** words","visible":true}]"#;
    let (types, _) = HEAD.split_once("component").unwrap();
    for (ty, rows, file) in [
        ("Document", ROWS, format!(r#"{{"blocks":{list}}}"#)),
        ("Block[]", "for block in doc key=block.id:", list.to_owned()),
    ] {
        let html = App::new(
            &format!("{types}data doc: {ty} from \"./doc.json\"\n\ncomponent Reader:\n  view:\n    column:\n      {rows}\n        text block.body markup=\"markdown\"\n"),
            false,
            ("doc.json", &file),
        )
        .publish("index.html");
        assert!(html.contains("Bold</"), "{html}");
        assert!(!html.contains("**") && !html.contains("<script"), "{html}");

        // The script of a page with state makes the rows from the formatted table.
        let app = App::new(
            &format!("{types}data doc: {ty} from \"./doc.json\"\n\ncomponent Reader:\n  state open = false\n  action toggle:\n    open = !open\n  view:\n    column:\n      button \"Toggle\" press=toggle\n      if open:\n        column:\n          {rows}\n            text block.body markup=\"markdown\"\n"),
            false,
            ("doc.json", &file),
        );
        let html = app.publish("index.html");
        assert!(html.contains("<script"), "{html}");
        let script: String = fs::read_dir(app.0.path().join("out"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "js"))
            .map(|path| fs::read_to_string(path).unwrap())
            .collect();
        let all = html + &script;
        assert!(all.contains("Bold") && !all.contains("**"), "{all}");
    }
}
