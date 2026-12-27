//! The pills of a Markdown `text` in the bytes that the Android canvas receives (LLP 1045.000).

use exact_android::{FixedMeasure, Session};
use exact_engine_api::{SafeAreaInsets, Viewport};

const VIEWPORT: Viewport = Viewport {
    width: 390.0,
    height: 844.0,
    font: 16.0,
};

const SOURCE: &str = r##"atom who link="who:"
component App:
  state look = "checkmark"
  state shown = true
  state said = "nothing"
  derive faces = [AtomFace(source="[Sam](who:1)", label="Sam Lee", icon=`symbol:${look}`, title="", color="light-dark(#112233, #445566)", backgroundColor="", direction="", ariaLabel="")]
  action pressed(e: AtomEvent):
    said = `${e.kind} ${e.href} ${e.start.toString()} ${e.end.toString()}`
  action change:
    look = "search"
  action hide:
    shown = false
  view:
    column:
      if shown:
        text "A&amp;k [Sam](who:1) **now**" markup="markdown" atoms="who" atomFaces=faces atompress=pressed testId="ask"
      text said testId="said"
      button "Change" press=change testId="change"
      button "Hide" press=hide testId="hide"
"##;

fn boot(source: &str) -> Result<Session, String> {
    let plan = contract::compile(source).unwrap().encode();
    Session::boot(&plan, 1, VIEWPORT, SafeAreaInsets::default(), FixedMeasure)
}

#[test]
fn a_text_without_markdown_sends_no_pills() {
    let mut session = boot("component App:\n  view:\n    text \"Ask Sam\"\n").unwrap();
    let delta = session.take_and_acknowledge_delta().unwrap();
    assert!(!delta.windows(4).any(|bytes| bytes == b"ATOM"));
}

#[cfg(not(any(exact_core_product, exact_inline_atoms)))]
#[test]
fn faces_need_a_host_that_draws_them() {
    let error = boot(SOURCE).err().unwrap();
    assert!(error.contains("exact_inline_atoms"), "{error}");
}

#[cfg(all(not(exact_core_product), exact_native, exact_inline_atoms))]
#[test]
fn a_dynamic_host_refuses_the_atoms_of_a_field() {
    let source = r#"atom who link="who:"
component App:
  view:
    textarea value="[Sam](who:1)" markup="markdown" atoms="who" atomFaces=[] aria-label="To"
"#;
    let error = boot(source).err().unwrap();
    assert!(error.contains("not in a `textarea`"), "{error}");
}

#[cfg(all(
    exact_native,
    exact_inline_atoms,
    exact_atom_press,
    exact_android_canvas
))]
mod wire;

#[cfg(all(
    exact_native,
    exact_inline_atoms,
    exact_atom_press,
    exact_android_canvas
))]
#[test]
fn a_pill_follows_its_face_its_scheme_and_its_text() {
    const ATOM_PRESS: u32 = 62;
    let mut session = boot(SOURCE).unwrap();
    let mut mirror = wire::Mirror::default();
    let mut next = |session: &mut Session| {
        let delta = session.take_and_acknowledge_delta().expect("a delta");
        mirror.apply(&delta);
        mirror.clone()
    };
    let find = |mirror: &wire::Mirror, id: &str| {
        let found = mirror.nodes.iter().find(|(_, node)| node.test_id == id);
        let (&id, node) = found.unwrap_or_else(|| panic!("missing `{id}`"));
        (id, node.generation, node.text.clone())
    };
    let row = |mirror: &wire::Mirror, dark: bool| {
        let (removals, rows) = mirror.atoms.clone().expect("a table of pills");
        assert!(removals.is_empty());
        let [(node, scheme, wire)] = &rows[..] else {
            panic!("{rows:?}");
        };
        assert_eq!((*node, *scheme), (find(mirror, "ask").0, dark));
        wire.split_once('\n').unwrap().1.to_owned()
    };

    let first = next(&mut session);
    let (ask, generation, text) = find(&first, "ask");
    assert_eq!(text, "A&k Sam Lee now");
    let check = row(&first, false);
    let start = r#"[[4,7,"4.8 -1 4 "#;
    assert!(check.starts_with(start), "{check}");
    let paths = |name| exact_android::symbols::encode_symbol(name).unwrap();
    let drawn = |name| format!(r#",2,"{}","[Sam](who:1)","#, paths(name));
    assert!(check.contains(&drawn("checkmark")), "{check}");

    let value = "8 20 0\n[Sam](who:1)".to_owned();
    assert!(session.native_event(first.revision, ask, generation, ATOM_PRESS, value, 16));
    let said = next(&mut session);
    assert_eq!(find(&said, "said").2, "who who:1 8 20");
    assert_eq!(said.atoms, None);

    // Only the icon changes. The text and its box stay as they are.
    let (change, generation, _) = find(&said, "change");
    assert!(session.press(said.revision, change, generation, 32));
    let changed = next(&mut session);
    let search = row(&changed, false);
    assert_eq!(search, check.replace(&drawn("checkmark"), &drawn("search")));

    assert!(session.set_dark(true));
    let dark = next(&mut session);
    assert_eq!(row(&dark, true), search);

    let (hide, generation, _) = find(&dark, "hide");
    assert!(session.press(dark.revision, hide, generation, 48));
    assert_eq!(next(&mut session).atoms, Some((vec![ask], vec![])));
}

#[cfg(all(
    exact_native,
    exact_inline_atoms,
    exact_atom_press,
    exact_android_canvas
))]
#[test]
fn a_pill_inside_a_paragraph_and_a_button_belongs_to_its_own_text() {
    const ATOM_PRESS: u32 = 62;
    let source = r#"atom who link="who:"
component App:
  state said = "nothing"
  action pressed(e: AtomEvent):
    said = e.href
  action outside:
    said = "button"
  view:
    column:
      text:
        text "By "
        text "[Sam](who:1)" markup="markdown" atoms="who" atomFaces=[] atompress=pressed testId="inner"
      button press=outside:
        text "[Lee](who:2)" markup="markdown" atoms="who" atomFaces=[] atompress=pressed testId="label"
      text said testId="said"
"#;
    let mut session = boot(source).unwrap();
    let mut mirror = wire::Mirror::default();
    mirror.apply(&session.take_and_acknowledge_delta().unwrap());
    let find = |mirror: &wire::Mirror, id: &str| {
        let (&id, node) = mirror
            .nodes
            .iter()
            .find(|(_, node)| node.test_id == id)
            .unwrap();
        (id, node.generation, node.text.clone())
    };
    let (_, rows) = mirror.atoms.clone().expect("a table of pills");
    let holders: Vec<u32> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        holders,
        [find(&mirror, "inner").0, find(&mirror, "label").0]
    );
    for (id, value, said) in [
        ("inner", "0 12 0\n[Sam](who:1)", "who:1"),
        ("label", "0 12 0\n[Lee](who:2)", "who:2"),
    ] {
        let (node, generation, _) = find(&mirror, id);
        let value = value.to_owned();
        assert!(session.native_event(mirror.revision, node, generation, ATOM_PRESS, value, 16));
        mirror.apply(&session.take_and_acknowledge_delta().unwrap());
        assert_eq!(find(&mirror, "said").2, said);
    }
}
