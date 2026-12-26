//! An image without a text alternative and a dialog without a name, found by one rule for every
//! target (LLP 1172.024 V11).

use contract::CompileError;

const FORMS: &str = r#"component App:
  state name = ""
  action rename:
    name = "Harbour"
  view:
    column:
      image "/bare.png"
      image "symbol:add"
      image "/blank.png" alt=" "
      image "/shown.png" alt="" role="img"
      image "/focus.png" alt="" tabindex=0
      image "/exposed.png" alt="" aria-hidden=false
      image "/unlabelled.png" aria-labelledby=""
      dialog id="untitled":
        h2 "Settings"
      row role="alertdialog" popover="auto":
        text "Save?"
      row role=(name == "" ? "button" : "group") aria-label="Pick":
        image "/switched.png"
      button aria-label="Add":
        image "/focusable.png" tabindex=-1
        image "symbol:add" title="Add"
        image "/uncaptioned.png" aria-labelledby=""
      image "/named.png" alt="A harbour"
      image "/label.png" aria-label="A harbour"
      image "/decoration.png" alt=""
      image "/bound.png" alt=name
      image "/hidden.png" aria-hidden=true
      text "A harbour" id="caption"
      image "/captioned.png" aria-labelledby="caption"
      column aria-hidden=true:
        row:
          image "/boxed.png"
      button aria-label="Rename" press=rename:
        row:
          image "/covered.png"
      row role=(name == "" ? "button" : "link") aria-label="Pick":
        image "/widget.png"
      dialog id="labelled" aria-label="Edit"
      dialog id="headed" aria-labelledby="heading":
        h2 "Edit" id="heading"
      dialog id="titled" title="Edit"
      dialog id="alert" role="alertdialog":
        text "Remove the harbour?"
        button "Cancel" commandfor="alert" command="close"
"#;

/// What a build for `target` finds, and whether that refuses the app.
fn found(source: &str, target: Option<&str>) -> (bool, Vec<CompileError>) {
    // Tests run on threads of one process, and each source is a file of its own.
    let name = format!("exact-undescribed-{}-{}", std::process::id(), source.len());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.contract");
    std::fs::write(&path, source).unwrap();
    let profile = contract_lower::Profile::Web;
    let Ok(advised) = contract::compile_path_for_build(&path, profile, target) else {
        panic!("the app loads for {target:?}");
    };
    let (compiled, mut found) = advised.compiled;
    std::fs::remove_dir_all(dir).unwrap();
    let refused = compiled.is_err();
    found.extend(compiled.err().unwrap_or_default());
    found.retain(|e| contract_lower::undescribed(&e.id).is_some());
    found.sort_by_key(|e| e.span);
    (refused, found)
}

#[test]
fn every_target_finds_the_same_images_and_dialogs_and_only_the_web_refuses() {
    let (_, expected) = found(FORMS, None);
    let lines: Vec<_> = expected.iter().map(|e| e.span.line).collect();
    assert_eq!(
        lines,
        [7, 8, 9, 10, 11, 12, 13, 14, 16, 19, 21, 22, 23],
        "{expected:?}"
    );
    for target in exact_plan::page::PLATFORMS {
        let (refused, found) = found(FORMS, Some(target));
        assert_eq!(refused, target == "web", "{target}: {found:?}");
        assert!(found.iter().all(|e| e.is_warning() != refused), "{target}");
        let said = |all: &[CompileError]| -> Vec<_> {
            let each = all.iter();
            each.map(|e| (e.id.clone(), e.span, e.message.clone()))
                .collect()
        };
        assert_eq!(said(&found), said(&expected), "{target}");
    }
}

#[test]
fn an_image_is_found_once_with_the_calls_that_show_it_unnamed() {
    let source = r#"component App:
  view:
    column:
      Photo(source="/a.png")
      button aria-label="Open":
        Photo(source="/b.png")
      column aria-hidden=true:
        Photo(source="/c.png")
      Card()
component Card:
  view:
    row:
      Photo(source="/d.png")
component Photo:
  props:
    source: string
  view:
    image source
"#;
    let (_, found) = found(source, Some("ios"));
    let [image] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert_eq!(image.span.line, 18);
    let calls: Vec<_> = image.related.iter().map(|r| r.span.line).collect();
    assert_eq!(calls, [4, 9, 13], "{image}");
    assert!(image
        .related
        .iter()
        .all(|r| r.note == "This call includes the image"));
}

/// A component that the type pass leaves unexpanded has its calls beside its body.
#[test]
fn a_shared_component_takes_what_its_calls_put_around_it() {
    let mut source = String::from("component App:\n  view:\n    column:\n");
    for _ in 0..12 {
        source += "      Pair(source=\"/a.png\")\n";
    }
    source += r#"component Pair(source: string):
  view:
    column:
      Photo(source=source)
      Photo(source=source)
component Photo(source: string):
  view:
    column:
      button:
        text "Open"
        image source
      image source
"#;
    let (_, found) = found(&source, Some("linux"));
    let [image] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert_eq!(image.span.line, 27, "{image}");
    let calls: Vec<_> = image.related.iter().map(|r| r.span.line).collect();
    let expected: Vec<_> = (4..=15).chain([19, 20]).collect();
    assert_eq!(calls, expected);
}

/// UIKit, AppKit, Android, Linux and Windows show the first text of an alert as its title. The
/// page refers only to a title that lowering marks, which is a literal.
#[test]
fn only_the_web_refuses_an_alert_whose_title_it_cannot_refer_to() {
    let source = r#"component App:
  state item = "Harbour"
  view:
    dialog id="alert" role="alertdialog":
      text `Remove ${item}?`
      button "Cancel" commandfor="alert" command="close"
"#;
    assert_eq!(found(source, Some("ios")).1, []);
    let (refused, found) = found(source, Some("web"));
    assert!(refused);
    assert_eq!(found[0].id, "lower-dialog-unnamed");
}
