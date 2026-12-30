//! `exact test app.contract`, for tests beside the components of the app.
use super::*;

const NOTES: &str = r#"type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)

component App:
  state draft = ""
  action typed(v: string):
    draft = v
  action add:
    write notes.add(Note(title=draft))
  view:
    column:
      input value=draft input=typed testId="draft" aria-label="Title"
      button "Add" press=add testId="add"
      list virtualized=true height=300 estimated-item-height=40:
        for n in notes:
          row height=40:
            text n.title testId="title"

test "a note is added and kept":
  type "draft" "Bread"
  tap "add"
  expect text "title" == "Bread"
  reload
  expect text "title" == "Bread"

test "the app opens empty":
  expect tree missing "title"
"#;

/// One test opens the build itself, and several share it.
#[test]
fn an_app_with_a_collection_runs_the_tests_in_its_own_file() {
    let (one, _) = NOTES.split_at(NOTES.rfind("\ntest ").unwrap());
    for (source, text) in [(NOTES, "2 tests, 0 failed"), (one, "1 tests, 0 failed")] {
        let dir = Dir::fresh().unwrap();
        let manifest = r#"{"app":{"id":"com.example.notes","name":"Notes"}}"#;
        std::fs::write(dir.0.join("app.json"), manifest).unwrap();
        std::fs::write(dir.0.join("app.contract"), source).unwrap();
        for file in [dir.0.join("app.contract"), "app.contract".into()] {
            let out = exact_test(&dir.0, file.to_str().unwrap());
            assert_eq!(out.text, text, "{:#?}", out.findings);
        }
    }
}

/// A run on a host is refused before anything is built, as is a file whose tests all need one.
#[test]
fn a_component_file_with_a_collection_is_sent_to_the_tests_of_the_app() {
    use crate::cli::{ios_test, web_test};
    let (component, _) = NOTES.split_at(NOTES.find("\ntest ").unwrap());
    let hosted =
        format!("{component}\ntest \"in a browser\" on web:\n  expect tree missing \"title\"\n");
    for source in [NOTES, &hosted] {
        let dir = Dir::fresh().unwrap();
        std::fs::write(dir.0.join("Notes.contract"), source).unwrap();
        let asked = request(&dir.0, "Notes.contract");
        for out in [
            exact_test(&dir.0, "Notes.contract"),
            web_test(&asked, &|_, _| Err("published".into())),
            ios_test(&asked, &|_, _| Err("published".into())),
        ] {
            let told: Vec<_> = out.findings.iter().map(|f| f.message.as_str()).collect();
            assert!(
                matches!(told[..], [why] if why.contains("Test this file through the app's tests")),
                "{told:?} {}",
                out.result
            );
        }
    }
}

#[test]
fn a_component_that_uses_one_with_a_collection_is_sent_there_too() {
    let (rows, tests) = NOTES.split_at(NOTES.find("\ntest ").unwrap());
    let dir = Dir::fresh().unwrap();
    std::fs::write(dir.0.join("rows.contract"), rows.replace("App", "Rows")).unwrap();
    let page =
        format!("use Rows from \"./rows.contract\"\ncomponent Page:\n  view:\n    Rows()\n{tests}");
    std::fs::write(dir.0.join("Page.contract"), page).unwrap();
    let out = exact_test(&dir.0, "Page.contract");
    let told: Vec<_> = out.findings.iter().map(|f| f.message.as_str()).collect();
    assert!(
        matches!(told[..], [why] if why.contains("Test this file through the app's tests")),
        "{told:?}"
    );
}
