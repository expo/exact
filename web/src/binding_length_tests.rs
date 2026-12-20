use super::*;

#[test]
fn a_windowed_row_reaches_live_length_selection() {
    for virtualized in [false, true] {
        let compiled = contract::compile(&format!(
            r#"component Dimensions
  state wide = false
  action toggle
    wide = !wide
  view
    column
      button press=toggle
        text "Toggle"
      list virtualized={virtualized} height=64
        for row in [0] key=row
          box width=(wide ? "60px" : "30px") height=32
"#
        ))
        .expect("the length is the row's only live style");
        let plan = Plan::new(&compiled);
        assert!(
            reachable_length(&plan),
            "virtualized={virtualized}: a mounted row's bound length must select live style"
        );
    }
}

#[test]
fn a_numeric_slot_takes_the_units_its_row_accepts() {
    use crate::regressions_tests::{fixture, refused};

    let source = include_str!("../tests/numeric-lengths.contract.in");
    let width = |value: &str| fixture(&source.replace("width=size", &format!("width=`{value}`")));
    for unit in ["em", "rem", "vw", "dvh"] {
        let (_temp, request) = width(&format!("${{size}}{unit}"));
        let site = crate::prepare(&request).unwrap();
        let html = std::str::from_utf8(&site.files["index.html"]).unwrap();
        assert!(html.contains(&format!("+'{unit};'")), "missing {unit}");
    }
    for value in ["${size}qu", "${size}vb", "${size}cqw", "${size}${gap}em"] {
        let (_temp, request) = width(value);
        refused(&request, "width needs a number or a numeric slot");
    }
    let (_temp, request) = width("calc(${size}em + 25px)");
    refused(&request, "width needs numeric slots in a fixed template");
}

#[test]
fn numeric_rows_bind_a_changing_number() {
    use crate::regressions_tests::fixture;

    let (_temp, request) = fixture(include_str!("../tests/numeric-rows.contract.in"));
    crate::prepare(&request).unwrap();
}

#[test]
fn numeric_style_templates_reject_invalid_literals_units_and_partial_slots() {
    use crate::regressions_tests::{fixture, refused};

    for style in [
        "aspect-ratio=`${n} / ${n} / 1`",
        "aspect-ratio=`${n} / -1`",
        "aspect-ratio=`${n} / 1.`",
        "aspect-ratio=`2${n} / 1`",
        "transform-origin=`${n}em 1px`",
        "transform-origin=`${n}px 1.px`",
        "line-height=`${n}em`",
        "line-height=`${n}px${n}px`",
    ] {
        let (name, template) = style.split_once('=').unwrap();
        let initial = if name == "aspect-ratio" { "2" } else { "2px" };
        let source = format!(
            r#"component App:
  state n = 2
  action more:
    n = n + 1
  view:
    column:
      button "More" press=more
      view {name}=(n == 2 ? "{initial}" : {template})
"#
        );
        let (_temp, request) = fixture(&source);
        refused(&request, &format!("{name} needs"));
    }
}

#[test]
fn a_changing_string_cannot_supply_a_numeric_style() {
    use crate::regressions_tests::{fixture, refused};

    for (view, first, next) in [
        ("text \"A\" line-height=styleValue", "10px", "20px"),
        ("view aspect-ratio=styleValue", "2", "3"),
        ("view aspect-ratio=styleValue.trim()", "2", "3"),
        ("view aspect-ratio=`${styleValue} / 1`", "2", "3"),
        ("svg:\n        circle cx=styleValue r=2", "2px", "3px"),
    ] {
        let source = format!(
            r#"component App:
  state styleValue = "{first}"
  action more:
    styleValue = "{next}"
  view:
    column:
      button "More" press=more
      {view}
"#
        );
        let (_temp, request) = fixture(&source);
        refused(&request, "needs finite constant alternatives");
    }
}
