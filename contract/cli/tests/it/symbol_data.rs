//! `symbol:` literals that reach an image through data: an unknown role, an alias.

/// The line and the symbol of each warning `id`, in order.
fn said<'a>(warnings: &'a [contract::CompileError], id: &str) -> Vec<(u32, &'a str)> {
    let named = warnings.iter().filter(|w| w.id == id);
    let mut said: Vec<_> = named
        .map(|w| (w.span.line, w.message.split('`').nth(1).unwrap()))
        .collect();
    said.sort_unstable();
    said
}

/// A literal an image reads through data is linted as a literal source is, once where it is
/// written; one that is compared, joined, shown as text or in an unused component is not.
#[test]
fn a_symbol_in_data_is_linted_where_it_is_written() {
    let src = r#"type Action = { label: string, icon: string }
fn unused() -> string = "symbol:unused"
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
      text (picked == "" ? "symbol:shown" : "symbol:mic")
      image "symbol:add" alt="symbol:shown"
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
    let said = |id: &str| said(&warnings, id);
    assert_eq!(
        said("lower-symbol-unknown"),
        [
            (3, "hart"),
            (6, "import"),
            (10, "pick"),
            (22, "card"),
            (29, "mark")
        ]
    );
    assert_eq!(
        said("lower-symbol-alias"),
        [
            (3, "trash"),
            (5, "gear"),
            (23, "sf/trash"),
            (39, "sf/gearshape"),
            (39, "sf/trash")
        ]
    );
    // Data keeps its text: each host resolves the alias when it draws.
    assert!(plan.strings.iter().any(|s| s == "symbol:gear"));
}

/// The router draws a screen and the shell, which no view uses by name.
#[test]
fn a_symbol_in_a_screen_and_the_shell_is_linted() {
    let src = r#"routes nav shell=Shell:
  home "/" Home
  notfound Lost

component App
  view
    outlet
component Shell
  slot
  derive marks = ["symbol:shell"]
  view
    column
      for m in marks key=m
        image m
      children
component Home
  view
    Card(icon="symbol:mic")
component Card
  props
    icon: string
  derive marks = ["symbol:card"]
  view
    column
      image icon
      for m in marks key=m
        image m
component Lost
  view
    text "Lost"
"#;
    let (plan, warnings) = contract::compile_warned(src);
    plan.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        said(&warnings, "lower-symbol-unknown"),
        [(10, "shell"), (22, "card")]
    );
    assert_eq!(said(&warnings, "lower-symbol-alias"), [(18, "mic")]);
}

/// A template in a component is a different literal at each use.
#[test]
fn a_tip_image_is_linted_as_an_image_is() {
    let src = r#"component App
  view
    Tipped(name="gearshape")
component Tipped
  props
    name: string
  view
    button "Go" id="go" tip="Pick" tipImage=`symbol:sf/${name}`
"#;
    let (plan, warnings) = contract::compile_warned(src);
    plan.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(said(&warnings, "lower-symbol-alias"), [(8, "sf/gearshape")]);
}

/// The compiler reads an image's literals in the arms of a `match` as it does in a ternary's.
#[test]
fn a_symbol_in_a_match_is_checked_and_written_as_its_role() {
    let app = |arms: [&str; 2]| {
        let [a, b] = arms;
        format!(
            r#"enum Kind = One | Two
component App
  state kind = Kind.One
  state name = some("x")
  view
    column
      image (match kind {{ case One => {a}, case Two => "symbol:add" }}) alt=""
      image (match name {{ case some(_) => "symbol:add", case none => {b} }}) alt=""
      button "Go" id="go" tip="Pick" tipImage=(match kind {{ case One => {a}, case Two => "symbol:add" }})
"#
        )
    };
    let (plan, warnings) =
        contract::compile_warned(&app(["\"symbol:gear\"", "`symbol:${\"trash\"}`"]));
    let strings = plan.unwrap_or_else(|e| panic!("{e}")).strings;
    let has = |s: &str| strings.iter().any(|x| x == s);
    assert!(
        has("symbol:settings") && has("symbol:delete"),
        "{strings:?}"
    );
    assert!(!has("symbol:gear") && !has("symbol:trash"), "{strings:?}");
    assert_eq!(
        said(&warnings, "lower-symbol-alias"),
        [(7, "gear"), (8, "trash"), (9, "gear")]
    );
    for arms in [
        ["\"symbol:gearr\"", "\"symbol:add\""],
        ["\"symbol:add\"", "\"symbol:gearr\""],
    ] {
        let error = contract::compile(&app(arms)).unwrap_err().to_string();
        assert!(error.contains("symbol `gearr` is not a role"), "{error}");
    }
}

/// A tip's image takes symbols alone, in every arm of a `match`.
#[test]
fn a_tip_image_in_a_match_is_checked() {
    for (arm, says) in [
        ("symbol:gearr", "symbol `gearr` is not a role"),
        ("photo.png", "given `photo.png`"),
    ] {
        let error = contract::compile(&format!(
            r#"component App
  state name = some("x")
  view
    button "Go" id="go" tip="Pick" tipImage=(match name {{ case some(_) => "symbol:add", case none => "{arm}" }})
"#
        ));
        let error = error.unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
    }
}

/// A filled form and a tint are judged by every arm; one computed arm may be any source.
#[test]
fn a_match_of_symbols_is_warned_as_one_symbol_is() {
    let warned = |none: &str| {
        let (plan, warnings) = contract::compile_warned(&format!(
            r#"component App
  state name = some("x")
  state other = "symbol:heart"
  view
    image (match name {{ case some(_) => "symbol:heart-fill", case none => {none} }}) alt="" -exact-symbol-variant="fill" -exact-tint-color="-exact-system-red"
"#
        ));
        plan.unwrap_or_else(|e| panic!("{e}"));
        let mut ids: Vec<_> = warnings.into_iter().map(|w| w.id).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(
        warned("\"symbol:star-fill\""),
        ["lower-symbol-tint", "lower-symbol-variant"]
    );
    assert_eq!(warned("other"), [""; 0]);
}

/// Words that a text or a label shows are no symbols, in the arms of a `match` too. Its subject
/// is read as other data is.
#[test]
fn the_words_of_a_match_that_is_shown_are_not_linted() {
    let src = r#"enum Kind = One | Two
fn kindOf(icon: string) -> Kind = icon == "" ? Kind.One : Kind.Two
component App
  state kind = Kind.One
  state on = true
  state name = some("x")
  view
    column
      text (match kind { case One => "symbol:gear", case Two => "symbol:hart" })
      text (match name { case some(_) => "symbol:hart", case none => (on ? "symbol:hart" : "b") })
      text (name ?? "symbol:hart")
      view role="img" aria-label=(match kind { case One => "symbol:gear", case Two => "symbol:hart" })
      text (match kindOf("symbol:mark") { case One => "symbol:hart", case Two => "b" })
"#;
    let (plan, warnings) = contract::compile_warned(src);
    plan.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(said(&warnings, "lower-symbol-unknown"), [(13, "mark")]);
    assert_eq!(said(&warnings, "lower-symbol-alias"), []);
}
