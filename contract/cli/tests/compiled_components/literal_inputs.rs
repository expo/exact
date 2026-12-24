use crate::compiled_components::{
    boot, compare, compile_both_source, find_by_test_id, snap_tree, Outcome, PropId,
};

#[test]
fn prop_fed_literal_attributes_match_inline() {
    for (name, ty, value, body, refusal) in [
        (
            "aria-hidden",
            "string",
            r#""false""#,
            "text id testId=id aria-hidden=value",
            None,
        ),
        (
            "aria-pressed",
            "string",
            r#""mixd""#,
            "text id testId=id aria-pressed=value",
            Some("lower-attr-value"),
        ),
        (
            "hover",
            "number",
            "0.5",
            "text id testId=id\n      :hover\n        opacity=value",
            None,
        ),
        (
            "loading",
            "string",
            r#""lazy""#,
            "column\n      image \"/sample.png\" loading=value testId=id",
            None,
        ),
        (
            "intersect-margin",
            "string",
            r#""20px""#,
            "text id testId=id intersect-margin=value",
            None,
        ),
        (
            "glassGroup",
            "number",
            "4",
            "column glassGroup=value testId=id",
            None,
        ),
        (
            "negative glassGroup",
            "number",
            "-2",
            "column glassGroup=value testId=id",
            Some("lower-attr-value"),
        ),
        (
            "image src",
            "string",
            r#""symbol:gear""#,
            "column\n      image value testId=id",
            None,
        ),
        (
            "backgroundMaterial",
            "string",
            r#""nope""#,
            "column testId=id backgroundMaterial=value",
            Some("lower-attr-value"),
        ),
        (
            "markup",
            "string",
            r#""nope""#,
            "text id testId=id markup=value",
            Some("lower-attr-value"),
        ),
    ] {
        let source = format!("component App\n  view\n    column\n      Badge(id=\"a\", value={value})\n      Badge(id=\"b\", value={value})\ncomponent Badge\n  props\n    id: string\n    value: {ty}\n  view\n    {body}\n");
        let pair = compile_both_source(&source).unwrap();
        match (&pair.0, &pair.1, refusal) {
            (Outcome::Accepted(compiled), Outcome::Accepted(_), None) => {
                assert!(compiled.component_uses.is_empty(), "{name}");
                if name == "image src" {
                    let runner = boot(compiled.redecode().unwrap()).unwrap();
                    for id in ["a", "b"] {
                        let node = runner
                            .kernel()
                            .node(find_by_test_id(&runner, id).unwrap())
                            .unwrap();
                        assert_eq!(node.props.str(PropId::ImageSource), Some("symbol:settings"));
                    }
                }
            }
            (Outcome::Refused(a), Outcome::Refused(b), Some(id)) => {
                assert_eq!((a.as_str(), b.as_str()), (id, id), "{name}");
            }
            _ => panic!("{name} has unexpected admission"),
        }
        compare(name, pair, &[]).unwrap();
    }
}

#[test]
fn shared_admission_checks_constant_derives() {
    for (row, value) in [
        ("margin-top", "nope"),
        ("color", "not-a-color"),
        ("aria-pressed", "mixd"),
    ] {
        let source = format!(
            "component App\n  view\n    column\n      Badge()\n      Badge()\n\
             component Badge\n  derive styled = {value:?}\n  view\n    text \"Badge\" {row}=styled\n"
        );
        assert!(
            matches!(
                compile_both_source(&source).unwrap(),
                (Outcome::Refused(a), Outcome::Refused(b)) if a == "lower-attr-value" && a == b
            ),
            "{row}"
        );
    }
}

/// A call with a key cannot expand. If the checks above cost it its frame, the page compiles
/// again without them. A style around the call, or around `children` in the component, then
/// does not reach the text inside.
#[test]
fn a_call_with_a_key_keeps_its_frame_where_others_expand() {
    let slot = "component Frame:\n  slot\n  view:\n    column:\n      children\n";
    for (call, card, equal) in [
        (
            "Card() key=1",
            "component Card:\n  view:\n    column height=90:\n      Rows()\ncomponent Rows:\n  view:\n    scroll:\n      text \"long\"\n",
            true,
        ),
        (
            "Card(tone=\"red\") key=1",
            "component Card(tone: string):\n  view:\n    column:\n      with style(color=tone):\n        text \"a\"\n",
            true,
        ),
        (
            "Card() key=1",
            "style Native:\n  appearance=\"auto\"\ncomponent Card:\n  view:\n    column:\n      button \"b\" class=Native\n",
            true,
        ),
        (
            "Card() key=1",
            "component Card:\n  view:\n    column:\n      Label(size=-1)\ncomponent Label(size: number):\n  state n = 0\n  view:\n    column:\n      if size > 0:\n        with style(font-size=size):\n          text `${n}`\n      else:\n        text `${n}`\n",
            true,
        ),
        (
            "Card(size=-1) key=1",
            "component Card(size: number):\n  view:\n    column:\n      if size > 0:\n        Label(size=size)\ncomponent Label(size: number):\n  view:\n    text \"a\" font-size=size\n",
            true,
        ),
        (
            "Frame() key=1:\n        Badge(tone=\"red\")",
            "component Badge(tone: string):\n  state n = 0\n  view:\n    column:\n      with style(color=tone):\n        text `${n}`\n",
            true,
        ),
        (
            "Card() key=1:\n        text \"in\"",
            "component Card:\n  slot\n  view:\n    column:\n      with style(color=\"red\"):\n        children\n",
            false,
        ),
        (
            "Card():\n        text \"in\"\n      Card():\n        text \"on\"",
            "component Card:\n  slot\n  view:\n    column:\n      with style(color=\"red\"):\n        Frame() key=1:\n          children\n",
            false,
        ),
        (
            "with style(color=\"red\"):\n        Card():\n          text \"in\"\n        Card():\n          text \"on\"",
            "component Card:\n  slot\n  view:\n    column:\n      Frame() key=1:\n        children\n",
            true,
        ),
        (
            "Wrap()",
            "component Wrap:\n  view:\n    column:\n      Card()\n      Card()\n      Card()\n      Card()\n      Card()\n      Card()\n      Card()\n      Card() key=1\ncomponent Card:\n  view:\n    column height=90:\n      Rows()\ncomponent Rows:\n  view:\n    scroll:\n      text \"long\"\n",
            true,
        ),
        (
            "with style(color=\"red\"):\n        Card() key=1",
            "component Card:\n  view:\n    column:\n      with style(color=\"red\"):\n        Row()\ncomponent Row:\n  state n = 0\n  view:\n    row:\n      text `${n}`\n",
            false,
        ),
    ] {
        let page = format!("component App:\n  view:\n    column:\n      {call}\n{card}{slot}");
        let keyed = contract::compile(&page).unwrap_or_else(|e| panic!("{page}\n{e}"));
        assert!(!keyed.component_defs.is_empty(), "{page}");
        // An expanded page refuses the size below zero, also in the arm that is off.
        let plain = page.replace(" key=1", "").replace("size=-1", "size=0");
        let plain = contract::compile_inline(&plain).unwrap();
        let [keyed, plain] = [keyed, plain].map(|plan| snap_tree(&boot(plan).unwrap()));
        assert_eq!(keyed == plain, equal, "{page}");
    }
}

/// Where each call with a key keeps its frame, the other calls pass the same checks as in a page
/// without a key.
#[test]
fn a_key_that_keeps_its_frame_leaves_the_other_calls_checked() {
    let frame = "component Frame:\n  slot\n  view:\n    column:\n      children\n";
    let page = |calls: &str, card: &str| {
        format!("component App:\n  view:\n    column:\n      {calls}\n{card}{frame}")
    };
    let field = "component Field(kind: string):\n  view:\n    column:\n      input type=kind aria-label=\"Email\"\n";
    let badge = "component Badge(tone: string):\n  view:\n    column:\n      with style(color=tone):\n        text \"a\"\n";
    let link = "component Link(shown: bool = true):\n  slot\n  view:\n    column:\n      text \"title\"\n      if shown:\n        link href=\"https://example.com\":\n          children\ncomponent Label:\n  view:\n    text \"label\"\n";
    for page in [
        page(
            "Card() key=1\n      with style(color=\"red\"):\n        Card()",
            "component Card:\n  view:\n    column:\n      text \"a\"\n",
        ),
        page(
            "Head() key=1\n      Frame() key=2:\n        Count()",
            "component Head:\n  view:\n    column:\n      Note()\ncomponent Note:\n  view:\n    column role=\"note\":\n      text \"n\"\ncomponent Count:\n  state n = 0\n  view:\n    column:\n      text `${n}`\n      Note()\n",
        ),
        // Lowering refuses the first form of these two pages, and then shares other calls.
        page(
            "Link():\n        Label() key=1\n      with style(color=\"red\"):\n        Link():\n          text \"in\"\n      Extra(show=false)",
            &format!("component Extra(show: bool):\n  view:\n    column:\n      if show:\n        Link():\n          text \"extra\"\n{link}"),
        ),
        page(
            "Link():\n        Label() key=1\n      Link():\n        Ask()\n      with style(color=\"red\"):\n        Link():\n          text \"in\"",
            &format!("type R = {{ t: string }}\ncomponent Ask:\n  resource got = wait() as shape R[]\n  view:\n    text got.length.toString()\n{link}"),
        ),
        page("Frame() key=1:\n        Field(kind=\"email\")", field),
        page("Frame() key=1:\n        Badge(tone=\"red\")", badge),
    ] {
        let keyed = contract::compile(&page).unwrap_or_else(|e| panic!("{page}\n{e}"));
        assert!(!keyed.component_defs.is_empty(), "{page}");
        let plain = page.replace(" key=1", "").replace(" key=2", "");
        let plain = contract::compile_inline(&plain).unwrap();
        let [keyed, plain] = [keyed, plain].map(|plan| snap_tree(&boot(plan).unwrap()));
        assert_eq!(keyed, plain, "{page}");
    }
    let wrong = page("Frame() key=1:\n        Badge(tone=\"not-a-color\")", badge);
    let refused = contract::compile(&wrong).unwrap_err();
    assert_eq!(refused.id, "lower-attr-value", "{refused}");
    // No call reaches the key.
    let red = "with style(color=\"red\"):\n        Label()\n        Label()";
    let plain = page(red, "component Label:\n  view:\n    text \"a\"\n");
    let keyed = format!("{plain}component Unused:\n  view:\n    column:\n      Label() key=1\n");
    let [keyed, plain] = [keyed, plain].map(|page| contract::compile(&page).unwrap().encode());
    assert_eq!(keyed, plain);
}

/// The second compile starts from what the build held before the first, and an `assert` compiles
/// its component as the app does.
#[test]
fn a_page_that_compiles_again_reports_once() {
    let page = r#"component App
  state length = 0
  action compute(a: string, b: string)
    length = a.replaceAll("x", b).split("").length
  view
    column
      text length.toString()
      Panel()
component Panel
  state n = 0
  action more:
    n = n + 1
  view
    column
      button "m" press=more
      Card() key=1
component Card
  view
    column height=90
      Rows()
component Rows
  view
    scroll
      text "long"
assert Panel():
  do more()
  expect n == 1
"#;
    let ids = |page: &str| {
        let (plan, warnings) = contract::compile_warned(page);
        plan.unwrap_or_else(|e| panic!("{page}\n{e}"));
        warnings.into_iter().map(|w| w.id).collect::<Vec<_>>()
    };
    let once = ids(&page.replace(" key=1", ""));
    assert_eq!(once, ["lower-termination-bound"]);
    assert_eq!(ids(page), once);
}
