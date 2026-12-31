//! The words of rows that a selection reaches without mounting them.
use super::*;

#[test]
fn a_list_gives_the_words_of_rows_that_are_not_mounted() {
    let plan = plan(
        r#"component App:
  state rows = range(300).map(i => `Row ${i}`)
  state other = 0
  action add:
    rows = rows.concat(["Last"])
  action change:
    rows = rows.map(row => row == "Row 200" ? "Changed" : row)
  action count:
    other = other + 1
  view:
    column:
      text "Outside" user-select="text"
      list virtualized=true user-select="text" height=100 estimated-item-height=20 testId="rows":
        for row, i in rows key=i:
          column white-space="pre" testId=`row-${i}`:
            text `${row}  x`
            scroll height=20:
              text "Fixed" text-transform="uppercase" white-space="normal"
            text "Excluded" user-select="none"
            button "Pressed" press=add
            column user-select="text":
              text "Of its own"
            Words(parts=["a", " b"])

component Words(parts: string[]):
  view:
    text white-space="pre-line":
      for part in parts key=part:
        text part font-weight=700
"#,
    );
    use crate::native_tables::NativeTables;
    let links = crate::Links {
        native: Some(&const { NativeTables::DYNAMIC.with_selection(true, true) }),
        ..crate::DYNAMIC
    };
    let space = Constraints::new(120 * 64, 160 * 64);
    let mut s = crate::boot_selected(&plan, 1, space, "/", 0., links).unwrap();
    let list = s.virtualized_list_slots()[0];
    let words = |s: &Session, rows| {
        let mut found = vec![];
        s.row_words(list, rows, &mut |row, words| {
            let words = words.into_iter().map(|w| (w.white_space, w.text));
            found.push((row, words.collect::<Vec<_>>()));
        })?;
        Some(found)
    };
    use exact_schema::WhiteSpace::{Normal, Pre, PreLine};
    let row = |i, first: &str| {
        let texts = [(Pre, first), (Normal, "FIXED"), (PreLine, "a b")];
        (i, texts.map(|(space, text)| (space, text.into())).to_vec())
    };
    // The first row is mounted and the others are not.
    let content = s.target("row-0").unwrap();
    let mounted = s.core().layout_output(content).unwrap().parent.unwrap();
    assert!(s.row_places().contains(&(mounted, 0)));
    assert!(s.target("row-250").is_none());
    assert_eq!(words(&s, 0..1).unwrap(), [row(0, "Row 0  x")]);
    let far = [row(250, "Row 250  x"), row(251, "Row 251  x")];
    assert_eq!(words(&s, 250..252).unwrap(), far);
    assert_eq!(words(&s, 299..301), None);

    let mut held = s.hold_rows(list).unwrap();
    s.action(ActionsId(2), &[]).unwrap();
    settle(&mut s, list, 1000.);
    assert!(s.holds_rows(&mut held));
    assert!(!s.row_places().contains(&(mounted, 0)));
    s.action(ActionsId(0), &[]).unwrap();
    assert!(s.holds_rows(&mut held), "a row after the others");
    s.action(ActionsId(1), &[]).unwrap();
    assert!(
        !s.holds_rows(&mut held),
        "other words in a row that is not mounted"
    );
}
