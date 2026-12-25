//! `symbol:` literals that reach an image through data: an unknown role, an alias.

/// A literal an image reads through data is linted as a literal source is, once where it is
/// written; one that is compared, joined, shown as text or in an unused component is not.
#[test]
fn a_symbol_in_data_is_linted_where_it_is_written() {
    let src = r#"type Action = { label: string, icon: string }
fn glyph(done: bool) -> string = done ? "symbol:trash" : "symbol:hart"
component App
  state picked = "symbol:gear"
  derive actions = [Action(label="Import", icon="symbol:import"), Action(label="Add", icon="symbol:add")]
  derive start = "symbol:heart-"
  derive joined = "symbol:arrow-" + picked
  action pick
    picked = "symbol:pick"
  view
    column
      button "Pick" press=pick
      text "symbol:shown"
      image glyph(picked == "symbol:compared")
      image `${start}fill`
      image joined
      for a in actions key=a.label
        image a.icon
      Card(item=Action(label="One", icon="symbol:card"))
      Card(item=Action(label="Two", icon="symbol:sf/trash"))
      Named(name="gearshape")
      Named(name="trash")
component Card
  props
    item: Action
  derive marks = ["symbol:mark"]
  view
    column
      image item.icon
      for m in marks key=m
        image m
component Named
  props
    name: string
  view
    image `symbol:sf/${name}`
component Unused
  derive icon = "symbol:unused"
  view
    image icon
"#;
    let (plan, warnings) = contract::compile_warned(src);
    let plan = plan.unwrap_or_else(|e| panic!("{e}"));
    let said = |id: &str| -> Vec<(u32, &str)> {
        let named = warnings.iter().filter(|w| w.id == id);
        let mut said: Vec<_> = named
            .map(|w| (w.span.line, w.message.split('`').nth(1).unwrap()))
            .collect();
        said.sort_unstable();
        said
    };
    assert_eq!(
        said("lower-symbol-unknown"),
        [
            (2, "hart"),
            (5, "import"),
            (9, "pick"),
            (19, "card"),
            (26, "mark")
        ]
    );
    assert_eq!(
        said("lower-symbol-alias"),
        [
            (2, "trash"),
            (4, "gear"),
            (20, "sf/trash"),
            (36, "sf/gearshape"),
            (36, "sf/trash")
        ]
    );
    // Data keeps its text: each host resolves the alias when it draws.
    assert!(plan.strings.iter().any(|s| s == "symbol:gear"));
}
