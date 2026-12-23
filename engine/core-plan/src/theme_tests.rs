use super::*;
use crate::tests::boot;
use exact_plan::{builder::PlanBuilder, ActionsId};
use std::cell::Cell;

thread_local! {
    /// Theme row names read on this thread.
    pub(super) static READ: Cell<usize> = const { Cell::new(0) };
}

const TOKENS: usize = 180;

/// A feed whose rows name six of the theme's tokens, declared out of name order.
fn feed(rows: usize) -> Plan {
    let named = [171, 90, 66, 7, 8, 3];
    let mut source = String::from("theme\n");
    for i in named {
        source.push_str(&format!("  token{i}=\"#{i:06x}\"\n"));
    }
    source.push_str(&format!(
        r##"component App
  state typed = false
  action type
    typed = !typed
  view
    column
      for i in range({rows}) key=i
        column background-color=(typed ? "token7" : "token8")
          text "Name" color=(typed ? "token171" : "token90")
          text "Body" color=(typed ? "token3" : "#123456")
          text "Time" color=(typed ? "#654321" : "token66")
"##
    ));
    let mut builder = PlanBuilder::from_plan(contract::compile(&source).unwrap());
    for i in (0..TOKENS)
        .map(|i| i * 77 % TOKENS)
        .filter(|i| !named.contains(i))
    {
        builder.theme_entry(&format!("token{i}"), "", &format!("#{i:06x}"));
    }
    builder.finish().unwrap()
}

/// The colour the first row's name is drawn in.
fn name_ink(session: &crate::Session) -> u32 {
    let scene = session.reader();
    let mut nodes = (0..).map_while(|i| scene.node_at(i));
    let name = nodes.find(|n| n.text == "Name").unwrap();
    name.layout.unwrap().color
}

#[test]
fn a_keystroke_searches_the_theme_instead_of_reading_every_row() {
    const ROWS: usize = 50;
    let plan = feed(ROWS);
    assert_eq!(plan.theme.len(), TOKENS);
    let mut session = boot(&plan, 1, Default::default()).unwrap();
    READ.set(0);
    session.action(ActionsId(0), &[]).unwrap();
    let turn = READ.get();
    assert_eq!(name_ink(&session), 0x0000abff);
    // A search reads a name for each halving and one more, then the row it lands on.
    let lookup = TOKENS.ilog2() as usize + 3;
    // Four coloured nodes a row, each looked up a bounded number of times.
    assert!(turn > 0 && turn <= ROWS * 4 * 2 * lookup, "{turn} names");
}

#[test]
fn a_search_answers_as_a_scan_of_the_declared_rows() {
    let mut plan = feed(1);
    // The second row of a name never answers for it.
    let mut second = plan.theme[0].clone();
    second.value = plan.theme[1].value;
    plan.theme.push(second);
    let theme = SessionTheme::open::<true>(&plan);
    let names = plan.theme.iter().map(|r| plan.str(r.name));
    for name in names.chain(["", "token", "token1711", "zebra", "#123456"]) {
        let [scanned, searched] = [entry(&plan, name), find(&plan, &theme.order, name)]
            .map(|r| r.map(std::ptr::from_ref));
        assert_eq!(searched, scanned, "{name:?}");
    }
}

#[test]
fn a_theme_is_indexed_from_sixteen_rows_with_one_word_a_row() {
    let full = feed(1);
    let mut plan = full.clone();
    for (rows, indexed) in [(0, None), (1, Some(0)), (15, Some(0)), (16, Some(16))] {
        plan.theme = full.theme[..rows].to_vec();
        let theme = SessionTheme::of(Some(crate::THEME), &plan);
        assert_eq!(theme.map(|t| t.order.capacity()), indexed, "{rows} rows");
    }
}
