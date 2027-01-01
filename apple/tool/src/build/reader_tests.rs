//! What an iOS app may ask of an `iframe`, and what it links for it.
use super::*;
use crate::admit_ios_plan;

const FRAME: &str = r#"component App:
  state place = 0
  action find:
    openFind("chapter")
  action again:
    reload("chapter")
  action loaded:
    place = 0
  action moved(left: number, top: number):
    place = top
  action follow(e: FrameNavigation):
    openURL(e.destination)
  view:
    column:
      button "Find" press=find
      button "Again" press=again
      iframe "/chapter.html" id="chapter" sandbox="" height=300 load=loaded navigate=follow scrollTop=place scroll=moved
"#;

fn app() -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("chapter.html"), "<p>Chapter</p>").unwrap();
    app
}

fn refusal(source: &str, app: &Path) -> crate::IosAdmissionRefusal {
    let plan = contract::compile(source).unwrap();
    let mut refusals = admit_ios_plan(&plan, app, false).unwrap_err();
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    refusals.remove(0)
}

#[test]
fn a_standalone_app_shows_its_documents() {
    let app = app();
    let plan = contract::compile(FRAME).unwrap();
    admit_ios_plan(&plan, app.path(), false).unwrap();
    let documents = uikit_documents(&plan, app.path()).unwrap();
    let [(key, body)] = documents.as_slice() else {
        panic!("{documents:?}");
    };
    assert_eq!(body, "<p>Chapter</p>");
    let reader = Reader::select(&plan).unwrap();
    assert!(reader.place && reader.messages.is_empty() && reader.closes.is_empty());
    for ids in [&reader.loads, &reader.navigations, &reader.scrolls] {
        assert_eq!(ids, &[*key]);
    }
    let resources = app.path().join("bundle");
    stage(&plan, app.path(), &resources).unwrap();
    let shipped = fs::read_to_string(resources.join(format!("WebViews/{key}.html"))).unwrap();
    assert_eq!(&shipped, body);
}

#[test]
fn only_a_scripted_reader_with_links_observes_taps() {
    let app = app();
    for scripts in [false, true] {
        let sandbox = if scripts { "allow-scripts" } else { "" };
        let source = FRAME.replace(r#"sandbox="""#, &format!(r#"sandbox="{sandbox}""#));
        let plan = contract::compile(&source).unwrap();
        admit_ios_plan(&plan, app.path(), false).unwrap();
        let reader = Reader::select(&plan).unwrap();
        let mut sources = Vec::new();
        reader.attach(false, &mut sources);
        assert_eq!(
            sources.iter().any(|p| p.ends_with("ReaderTapGate.swift")),
            scripts
        );
    }
}

#[test]
fn an_app_without_a_document_links_no_reader() {
    let app = app();
    let plan = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
    assert!(Reader::select(&plan).is_none());
    let resources = app.path().join("bundle");
    stage(&plan, app.path(), &resources).unwrap();
    assert!(!resources.exists());

    // A stale command alone must not produce an iframe finding with no affected nodes.
    let posts = FRAME.replace("reload(\"chapter\")", "postMessage(\"on\", \"chapter\")");
    let mut stale = contract::compile(&posts).unwrap();
    stale.nodes = plan.nodes;
    assert!(uikit_documents(&stale, app.path()).unwrap().is_empty());
}

#[test]
fn ios_refuses_what_its_reader_cannot_do_and_names_a_remedy() {
    let app = app();
    let heard = FRAME.replace(
        "  view:",
        "  action heard(text: string):\n    place = 0\n  view:",
    );
    let posts = FRAME.replace("reload(\"chapter\")", "postMessage(\"on\", \"chapter\")");
    for sandbox in ["", r#"sandbox="allow-forms""#] {
        let error = refusal(&FRAME.replace(r#"sandbox="""#, sandbox), app.path());
        assert!(
            error.message.contains(r#"sandbox="""#) && error.message.contains("navigate="),
            "{error:?}"
        );
    }
    let scripted = FRAME.replace("sandbox=\"\"", "sandbox=\"allow-scripts\"");
    for (source, says) in [
        (
            FRAME.replace("/chapter.html", "https://example.org/"),
            "`scroll=`",
        ),
        (
            FRAME.replace("/chapter.html", "/missing.html"),
            "cannot read",
        ),
        (
            FRAME.replace("/chapter.html", "/../chapter.html"),
            "a local HTML file",
        ),
        (
            scripted.replace(" navigate=follow", ""),
            "needs sandbox=\"\"",
        ),
        (heard.replace("load=loaded", "message=heard"), "`message=`"),
        (scripted.replace("load=loaded", "close=loaded"), "`close=`"),
        (
            heard.replace(r#"sandbox="""#, r#"sandbox="allow-scripts" message=heard"#),
            "`message=`",
        ),
        (FRAME.replace("load=loaded", "close=loaded"), "`close=`"),
        (
            FRAME
                .replace("/chapter.html", "https://example.org/")
                .replace(" scrollTop=place scroll=moved", "")
                .replace(r#"sandbox="""#, r#"partition="persist:work""#),
            "`partition`",
        ),
        (posts, "`postMessage`"),
    ] {
        let refusal = refusal(&source, app.path());
        assert!(refusal.message.contains(says), "{refusal:?}");
        assert!(refusal.message.contains("iOS iframe"), "{refusal:?}");
        assert_eq!(refusal.key.as_deref(), Some("host.ios.unpresented-iframe"));
        assert_eq!(refusal.nodes.len(), 1);
        let guidance = refusal.guidance.unwrap();
        for hint in [
            "app-owned widget",
            "Build a widget",
            "modules/AUTHORING.md",
            "`by platform`",
        ] {
            assert!(guidance.contains(hint), "{guidance}");
        }
    }
    let plan = contract::compile(FRAME).unwrap();
    let refusals = admit_ios_plan(&plan, app.path(), true).unwrap_err();
    assert!(
        refusals
            .iter()
            .any(|r| r.key.as_deref() == Some("host.ios.unpresented-iframe")
                && r.message.contains("standalone UIKit app")),
        "{refusals:?}"
    );
    fs::write(app.path().join("delivery.json"), "{}").unwrap();
    let error = uikit_documents(&plan, app.path()).unwrap_err();
    assert!(error.contains("delivery.json"), "{error}");
}

#[test]
fn only_a_reader_with_a_selection_button_links_the_menu() {
    use crate::build::{
        core_product::{Own, Selected},
        swift_link, BuildAction,
    };

    let app = app();
    let source = FRAME.replace(
        "  view:",
        "  action mark(s: Selection):\n    place = s.start\n  view:",
    );
    for (menu, extra) in [
        (false, ""),
        (true, "      button \"Mark Read\" aria-controls=\"chapter\" -exact-menu=\"selection\" press=mark\n"),
    ] {
        let plan = contract::compile(&(source.clone() + extra)).unwrap();
        admit_ios_plan(&plan, app.path(), false).unwrap();
        let mut own = Selected::of(&BuildAction::LinkOwn(Own::Core));
        own.select_app_providers(&plan, &serde_json::Value::Null, true)
            .unwrap();
        let mut sources = Vec::new();
        swift_link::select_opt_in_hosts(&plan, app.path(), false, false, false, &mut sources, &own)
            .unwrap();
        let swift = sources.iter().any(|p| p.ends_with("reader/ReaderSelection.swift"));
        let archive = own.ios_plan(false, ("rust-native", "aarch64-apple-ios", "session"), true);
        let core = archive.product_rustflags().contains(&"exact_reader_selection");
        assert_eq!((swift, core), (menu, menu));
    }
}

#[test]
fn only_a_reader_under_a_bar_links_the_insets() {
    use crate::build::{
        core_product::{Own, Selected},
        swift_flags::swift_defines,
        swift_link, BuildAction,
    };

    let app = app();
    for (padding, expected) in [
        ("", false),
        (" scroll-padding-bottom=(place > 0 ? 80 : 34)", true),
    ] {
        let plan = contract::compile(&FRAME.replace("height=300", &format!("height=300{padding}")))
            .unwrap();
        admit_ios_plan(&plan, app.path(), false).unwrap();
        let mut own = Selected::of(&BuildAction::LinkOwn(Own::Core));
        own.select_app_providers(&plan, &serde_json::Value::Null, true)
            .unwrap();
        let archive = own.ios_plan(false, ("rust-native", "aarch64-apple-ios", "session"), true);
        assert_eq!(
            archive.product_rustflags().contains(&"exact_reader_edges"),
            expected
        );
        let hooks = swift_link::select_opt_in_hosts(
            &plan,
            app.path(),
            false,
            false,
            false,
            &mut Vec::new(),
            &own,
        )
        .unwrap();
        let flags = swift_link::host_defines(&hooks, &Default::default());
        assert_eq!(swift_defines(flags).any(|s| s == "READER_EDGES"), expected);

        let inputs = CapturedInputs::for_plan(&plan, false, hooks.scroll, false, false);
        let mut swift = String::new();
        emit(&hooks, inputs, &mut String::new(), &mut swift);
        let (_, face) = swift.split_once("func syncReaderFace(").unwrap();
        assert_eq!(face.contains(".scrollpolicy"), expected);
        assert_eq!(face.contains("reader.covered ="), expected);
    }
}

#[test]
fn only_a_reader_with_fetch_links_the_image_provider() {
    use crate::build::{
        core_product::{Own, Selected},
        swift_flags::swift_defines,
        swift_link, BuildAction,
    };
    let app = app();
    let root = app.path();
    let module = root.join("modules/library");
    fs::create_dir_all(module.join("ios")).unwrap();
    fs::write(module.join("ios/Library.swift"), "import Foundation").unwrap();
    fs::write(module.join("module.contract"), "type Illustration = { type: string, body: bytes }\nmodule:\n  async illustration(book: string, path: string) -> Illustration\n").unwrap();
    fs::write(
        root.join("app.json"),
        r#"{"app":{"name":"Book","id":"example.book"},"packages":["local/library"]}"#,
    )
    .unwrap();
    let path = root.join("app.contract");
    let illustrated = r#"use illustration from "local/library"
component App:
  state book = "a"
  view:
    iframe "/chapter.html" sandbox="" fetch=illustration(book)
"#;
    let plain = r#"component App:
  view:
    iframe "/chapter.html" sandbox=""
"#;
    for (source, expected) in [(illustrated, true), (plain, false)] {
        fs::write(&path, source).unwrap();
        let contract::PortCompiled::Ordinary(plan, _) =
            contract::compile_path_ported_for_target(&path, "ios").unwrap()
        else {
            panic!("expected an ordinary reader");
        };
        admit_ios_plan(&plan, root, false).unwrap();
        let mut own = Selected::of(&BuildAction::LinkOwn(Own::Core));
        own.select_app_providers(&plan, &serde_json::Value::Null, true)
            .unwrap();
        let archive = own.ios_plan(false, ("rust-native", "aarch64-apple-ios", "session"), true);
        assert_eq!(
            archive.product_rustflags().contains(&"exact_reader_fetch"),
            expected
        );
        let mut sources = vec![];
        let hooks =
            swift_link::select_opt_in_hosts(&plan, root, false, false, false, &mut sources, &own)
                .unwrap();
        let flags = swift_link::host_defines(&hooks, &Default::default());
        assert_eq!(
            swift_defines(flags).any(|s| s == "READER_ILLUSTRATIONS"),
            expected
        );
        for file in ["ReaderImages.swift", "ReaderProvider.swift"] {
            assert_eq!(sources.iter().any(|p| p.ends_with(file)), expected);
        }
        let inputs = CapturedInputs::for_plan(
            &plan,
            false,
            hooks.scroll,
            false,
            hooks.needs_shown_input(false),
        );
        let mut swift = String::new();
        emit(&hooks, inputs, &mut String::new(), &mut swift);
        assert_eq!(swift.contains("local/library.illustration"), expected);
    }
}

#[test]
fn a_reader_links_the_page_delegate_only_for_https() {
    let dir = app();
    for (src, page) in [("https://example.com/", true), ("/chapter.html", false)] {
        let app = FRAME
            .replace("/chapter.html", src)
            .replace(" scrollTop=place scroll=moved", "");
        let plan = contract::compile(&app).unwrap();
        admit_ios_plan(&plan, dir.path(), false).unwrap();
        let mut sources = Vec::new();
        Reader::select(&plan).unwrap().attach(true, &mut sources);
        assert_eq!(
            sources.iter().any(|p| p.ends_with("ReaderPageGate.swift")),
            page
        );
    }
}
