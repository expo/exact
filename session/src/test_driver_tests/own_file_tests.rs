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

#[test]
fn a_component_file_with_a_collection_is_sent_to_the_tests_of_the_app() {
    let dir = Dir::fresh().unwrap();
    std::fs::write(dir.0.join("Notes.contract"), NOTES).unwrap();
    let out = exact_test(&dir.0, "Notes.contract");
    let told = &out.findings[0].message;
    assert!(
        told.contains("Test this file through the app's tests"),
        "{told}"
    );
}
