//! A call in an arm whose read follows state of that arm, with no `key` written.
use super::Value;
use exact_core_engine::CoreEngine;
use exact_engine_api::{Engine, Reply, Verdict, DEFAULT_VIEWPORT};
use exact_plan::EventKind;

const EDITOR: &str = r#"
component Editor:
  state draft = "hi"
  resource size = count(draft)
  view:
    column:
      input bind=draft aria-label="Draft" testId="draft"
      text `Length: ${size.length}` testId="size"
"#;

/// An app that shows `view` under its `shown`, with these other declarations.
fn app(view: &str, declarations: &str) -> String {
    let view = view.replace('\n', "\n      ");
    format!(
        r#"type Size = {{ length: number }}
enum Mode = Open | Closed
source count(text: string) -> Size:
  url "https://count.example/{{text}}"

component App:
  state shown = true
  state picked: string? = some("a")
  action toggle:
    picked = shown ? none : some("a")
    shown = !shown
  view:
    column:
      button "Toggle" press=toggle testId="toggle"
      {view}
{declarations}"#
    )
}

fn length(length: usize) -> Reply {
    Reply::Response {
        status: 200,
        headers: vec![],
        body: format!(r#"{{"length":{length}}}"#).into_bytes(),
    }
}

struct Page(CoreEngine);

impl Page {
    fn open(source: &str) -> Self {
        let plan = contract::compile(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        let mut r = crate::exact_runner::from_plan_viewport(plan, 1, DEFAULT_VIEWPORT).unwrap();
        r.open("/").unwrap();
        Self(r)
    }

    /// Answer each request with the length of its text, and return the texts.
    fn answer(&mut self) -> Vec<String> {
        let work = self.0.take_work();
        (work.into_iter())
            .map(|work| {
                let text = work.url.rsplit('/').next().unwrap().to_owned();
                let verdict = self.0.deliver(&work.capability, length(text.len()));
                assert_eq!(verdict, Verdict::Accepted, "{text}");
                text
            })
            .collect()
    }

    fn press(&mut self, id: &str) {
        let pressed = self.0.dispatch_test_id_event(id, EventKind::Press, None);
        pressed.unwrap();
    }

    fn write(&mut self, text: &str) {
        let text = Some(Value::str(text));
        let written = self
            .0
            .dispatch_test_id_event("draft", EventKind::Input, text);
        written.unwrap();
    }

    fn size(&mut self) -> String {
        super::keyed::shown(&mut self.0, "size")
    }
}

/// Type, read the length, close the arm and open it. `other` is what the other arm asks.
fn starts_again(source: &str, other: &[&str]) {
    let mut page = Page::open(source);
    assert_eq!(page.answer(), ["hi"], "{source}");
    assert_eq!(page.size(), "Length: 2");
    page.write("draft");
    assert_eq!(page.answer(), ["draft"], "{source}");
    assert_eq!(page.size(), "Length: 5");
    // The arm takes the request with it.
    page.write("gone");
    let gone = page.0.take_work().pop().unwrap();
    page.press("toggle");
    assert_eq!(
        page.0.deliver(&gone.capability, length(4)),
        Verdict::Cancelled
    );
    assert_eq!(page.answer(), other, "{source}");
    page.press("toggle");
    assert_eq!(page.answer(), ["hi"], "{source}");
    assert_eq!(page.size(), "Length: 2");
}

#[test]
fn a_call_in_an_arm_reads_from_its_own_state_without_a_key() {
    let forwards = r#"
component Wrapper:
  state draft = "hi"
  view:
    column:
      input bind=draft aria-label="Draft" testId="draft"
      Size(value=draft)
component Size(value: string):
  resource size = count(value)
  view:
    text `Length: ${size.length}` testId="size"
"#;
    let holds = format!("\ncomponent Holder:\n  view:\n    column:\n      Editor()\n{EDITOR}");
    let frame =
        format!("\ncomponent Frame:\n  slot\n  view:\n    column:\n      children\n{EDITOR}");
    let derived = EDITOR.replace(
        "  resource size = count(draft)",
        "  derive asked = draft\n  derive ready = asked != \"\"\n  resource size = count(asked) when ready",
    );
    for (view, declarations, other) in [
        ("if shown:\n  Editor()", EDITOR, &[][..]),
        ("if shown:\n  Editor()\nelse:\n  Editor()", EDITOR, &["hi"]),
        ("match (shown ? Mode.Open : Mode.Closed):\n  Open:\n    Editor()\n  Closed:\n    text \"Closed\"", EDITOR, &[]),
        ("match picked:\n  some(v):\n    Editor()\n  none:\n    text \"None\"", EDITOR, &[]),
        ("match picked:\n  some(v):\n    Editor()\n  none:\n    Editor()", EDITOR, &["hi"]),
        ("if picked != none:\n  if shown:\n    Editor()", EDITOR, &[]),
        ("if shown:\n  Wrapper()", forwards, &[]),
        ("if shown:\n  Holder()", &holds, &[]),
        ("if shown:\n  Frame():\n    Editor()", &frame, &[]),
        ("if shown:\n  Editor()", &derived, &[]),
    ] {
        starts_again(&app(view, declarations), other);
    }
    // The plan is that of a written key.
    let plan = |source: &str| contract::compile(source).unwrap().encode();
    let bare = app("if shown:\n  Editor()", EDITOR);
    assert!(plan(&bare) == plan(&bare.replace("  Editor()\n", "  Editor() key=true\n")));
}

#[test]
fn a_call_that_needs_no_key_has_no_region_of_its_own() {
    let constant = EDITOR.replace("count(draft)", "count(\"hi\")");
    let regions = |call: &str| {
        let source = app(&format!("if shown:\n  {call}"), &constant);
        contract::compile(&source).unwrap().regions.len()
    };
    assert_eq!(regions("Editor()") + 1, regions("Editor() key=true"));
}

/// Both calls have a literal key, or the inner one has none and stands under a condition.
#[test]
fn a_read_below_a_keyed_call_has_the_row_of_that_call() {
    let story = |view: &str| {
        let view = view.replace('\n', "\n      ");
        format!("\ncomponent Story:\n  state more = true\n  action flip:\n    more = !more\n  view:\n    column:\n      button \"More\" press=flip testId=\"more\"\n      {view}\n")
    };
    for (call, inner) in [
        (
            "if shown:\n  Story() key=\"story\"",
            "Editor() key=\"editor\"",
        ),
        ("if shown:\n  Story()", "Editor() key=\"editor\""),
        ("if shown:\n  Story() key=\"story\"", "Editor()"),
    ] {
        starts_again(&app(call, &(story(inner) + EDITOR)), &[]);
    }
    // A condition of the story starts and ends the read, and the draft stays in the story.
    let inner =
        "input bind=draft aria-label=\"Draft\" testId=\"draft\"\nif more:\n  Size(value=draft)";
    let size = "\ncomponent Size(value: string):\n  resource size = count(value)\n  view:\n    text `Length: ${size.length}` testId=\"size\"\n";
    let held = story(inner).replace("  state more", "  state draft = \"hi\"\n  state more") + size;
    for key in ["", " key=\"story\""] {
        let source = app(&format!("if shown:\n  Story(){key}"), &held);
        starts_again(&source, &[]);
        let mut page = Page::open(&source);
        page.answer();
        page.write("draft");
        let open = page.0.take_work().pop().unwrap();
        page.press("more");
        assert_eq!(
            page.0.deliver(&open.capability, length(5)),
            Verdict::Cancelled
        );
        page.write("longer");
        assert!(page.answer().is_empty(), "{source}");
        page.press("more");
        assert_eq!(page.answer(), ["longer"], "{source}");
        assert_eq!(page.size(), "Length: 6");
    }
}

/// The refusal stands at the call, names the read and the state, and is the only one.
#[test]
fn a_call_that_no_key_can_help_says_what_to_change() {
    let pane = format!("\ncomponent Pane:\n  state more = true\n  action flip:\n    more = !more\n  view:\n    column:\n      button \"More\" press=flip\n      if more:\n        Editor()\n{EDITOR}");
    let takes = EDITOR
        .replace("Editor:", "Editor(v: string):")
        .replace("draft = \"hi\"", "draft = v");
    let screen = format!("\ncomponent Home:\n  state shown = true\n  view:\n    column:\n      if shown:\n        Editor()\n{EDITOR}");
    let routed = app("outlet", &screen).replace(
        "component App:",
        "routes nav:\n  home \"/\" Home\n\ncomponent App:",
    );
    for (source, id, call, says) in [
        (
            app("if shown:\n  Pane()", &pane),
            "syntax-child-request-state",
            "Editor()",
            "reads `draft`, a state of `Editor`, which a condition inside `Pane` shows. A read can follow only state that lasts as long as `Pane`. Declare `draft` in `Pane` and pass it to `Editor` as a prop.",
        ),
        (
            app("for id in [1, 2] key=id:\n  Editor()", EDITOR),
            "syntax-child-request-state",
            "Editor()",
            "reads `draft`, a state that starts in each row, which the root cannot read.",
        ),
        (
            app("match picked:\n  some(v):\n    Editor(v=v)\n  none:\n    text \"None\"", &takes),
            "syntax-child-request-state",
            "Editor(v=v)",
            "follows a state that starts from `v`, which an arm around this call owns or binds.",
        ),
        (
            app("match picked:\n  some(v):\n    Editor(v=v)\n  none:\n    text \"None\"", &takes.replace("count(draft)", "count(v)")),
            "syntax-child-request-state",
            "Editor(v=v)",
            "reads `v`, which an arm around this call owns or binds and the root cannot read.",
        ),
        (
            routed,
            "syntax-child-request-place",
            "Editor()",
            "`Editor` cannot own its resource `size` here. On a route's screen, call it where it shows as long as the screen does",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.contract");
        std::fs::write(&path, &source).unwrap();
        let errors = contract::compile_path_all(&path, false)
            .map(drop)
            .unwrap_err();
        let [error] = errors.as_slice() else {
            panic!("{errors:?}\n{source}");
        };
        let line = source.lines().nth(error.span.line as usize - 1).unwrap();
        assert_eq!((error.id.as_str(), line.trim()), (id, call), "{error}");
        assert!(error.message.contains(says), "{error}");
        if id == "syntax-child-request-state" {
            assert!(error.message.starts_with("`Editor`'s resource `size` "), "{error}");
        }
    }
}
