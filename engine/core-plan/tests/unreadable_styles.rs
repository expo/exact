//! A value from data that a style cannot read costs that style and not the page. A view that
//! already shows the style keeps it, and the turn that brought the value is refused.
use exact_core_plan::{ActionError, Admitted, RootSettings, Session, StyleColumn};
use exact_plan::{ActionsId, Plan, SlotsId, Value};
use std::sync::Arc;

const COLUMNS: [StyleColumn; 5] = [
    StyleColumn::Web,
    StyleColumn::Neutral,
    StyleColumn::Ios,
    StyleColumn::Mac,
    StyleColumn::Material,
];

fn open(source: &str, column: StyleColumn) -> Result<Session, String> {
    let plan = contract::compile(source).unwrap();
    exact_core_link::boot(&plan, 7, Default::default(), column)
}

fn colour(session: &Session, id: &str) -> u32 {
    let node = session.target(id).unwrap();
    session.core().computed_style(node).unwrap().color
}

#[test]
fn a_keyed_card_opens_without_an_invalid_colour_as_an_inline_one_does() {
    let source = r#"component App:
  state tone = "nope"
  action paint(next: string):
    tone = next
  view:
    column color="green":
      text "Inline" testId="inline" color=tone
      Card(tone=tone) key="card"
component Card(tone: string):
  view:
    text "Keyed" testId="keyed" color=tone
"#;
    for column in COLUMNS {
        let mut session = open(source, column).unwrap();
        let green = colour(&session, "inline");
        assert_eq!(colour(&session, "keyed"), green, "{column:?}");
        let journal = session.journal();
        assert!(
            (journal.iter()).any(|l| l == "view 3: invalid text-color value; unset"),
            "{journal:?}"
        );

        session
            .action(ActionsId(0), &[Value::str("#ff0000")])
            .unwrap();
        assert_eq!(colour(&session, "keyed"), 0xff0000ff);
        // The card shows a colour now, and keeps it.
        assert!(matches!(
            session.action(ActionsId(0), &[Value::str("nope")]),
            Err(ActionError::MalformedStyle { .. })
        ));
        assert_eq!(colour(&session, "keyed"), 0xff0000ff);
    }
}

#[test]
fn a_row_that_a_later_turn_mounts_costs_only_its_unreadable_styles() {
    let source = r##"component App:
  state tones = ["#ff0000"]
  action add(tone: string):
    tones = ["#ff0000", tone]
  view:
    column color="green":
      text "Plain" testId="plain"
      for tone in tones key=tone:
        text tone testId=tone color=tone background-color=tone border-top-color=tone border-top-style="solid"
"##;
    for column in COLUMNS {
        let mut session = open(source, column).unwrap();
        session.action(ActionsId(0), &[Value::str("nope")]).unwrap();
        assert_eq!(colour(&session, "#ff0000"), 0xff0000ff);
        assert_eq!(colour(&session, "nope"), colour(&session, "plain"));
        let lines = ["text-color", "background-color", "border-color-top"]
            .map(|style| format!("view 3: invalid {style} value; unset"));
        let journal = session.journal();
        assert!(lines.iter().all(|l| journal.contains(l)), "{journal:?}");
    }
}

struct Stored;
impl RootSettings for Stored {
    fn load(&self, _: &Plan, _: SlotsId) -> Option<Value> {
        Some(Value::str("grid"))
    }
    fn save(&self, _: &Plan, _: SlotsId, _: &Value) {}
}

#[test]
fn a_word_outside_a_saved_choice_leaves_the_style_unset() {
    for (style, on, off) in [
        ("display", "flex", "none"),
        ("flex-wrap", "wrap", "nowrap"),
        ("justify-content", "center", "flex-start"),
        ("text-align", "left", "right"),
        ("color", "red", "blue"),
        ("background-color", "red", "blue"),
        ("border-top-style", "solid", "none"),
        ("border-top-color", "red", "blue"),
        ("line-height", "20px", "30px"),
    ] {
        let source = format!(
            r#"component App:
  state word = "{on}" persist
  action choose:
    word = "{off}"
  view:
    column:
      column {style}=word:
        text "Direct"
      for id in ["row"] key=id:
        column {style}=word:
          text id
"#
        );
        let plan = contract::compile(&source).unwrap();
        for column in COLUMNS {
            let links = exact_core_link::dynamic(column);
            let mut admitted = Admitted::<true, { u32::MAX }>::new(&plan, links).unwrap();
            admitted.set_root_settings(Arc::new(Stored));
            let mut session = admitted
                .boot(1, Default::default(), "/", 0.)
                .unwrap_or_else(|e| panic!("{style} {column:?}: {e}"));
            assert!(!session.journal().is_empty(), "{style} {column:?}");
            session.action(ActionsId(0), &[]).unwrap();
        }
    }
}

#[test]
fn a_value_that_stays_unreadable_does_not_refuse_the_other_changes_of_its_view() {
    let source = r#"fn tone(item: string) -> string = item.slice(0, 4)
fn name(item: string) -> string = item.slice(5, 8)
component App:
  state item = "nope Old"
  action rename:
    item = "nope New"
  view:
    column:
      text name(item) testId="direct" background-color=tone(item) color=tone(item)
      for id in ["row"] key=id:
        text name(item) testId=id background-color=tone(item) color=tone(item)
"#;
    for column in COLUMNS {
        let mut session = open(source, column).unwrap();
        session.action(ActionsId(0), &[]).unwrap();
        for id in ["direct", "row"] {
            let node = session.target(id).unwrap();
            assert_eq!(
                session.reader().get(node).unwrap().text,
                "New",
                "{column:?}"
            );
        }
    }
}

#[test]
fn a_cleared_style_is_one_that_its_view_has_not_set() {
    for style in ["color", "background-color", "border-top-color"] {
        let source = format!(
            r##"component App:
  state tone = "#ff0000"
  action paint(next: string):
    tone = next
  view:
    column:
      text "Direct" {style}=tone
      for id in ["row"] key=id:
        text id {style}=tone
"##
        );
        for column in COLUMNS {
            let mut session = open(&source, column).unwrap();
            for tone in ["unset", "nope", "#00ff00"] {
                session
                    .action(ActionsId(0), &[Value::str(tone)])
                    .unwrap_or_else(|e| panic!("{style} {column:?} {tone}: {e:?}"));
            }
            assert!(session.action(ActionsId(0), &[Value::str("nope")]).is_err());
        }
    }
}
