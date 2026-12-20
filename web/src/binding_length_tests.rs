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
fn calculated_lengths_require_whole_number_slots() {
    use crate::regressions_tests::{fixture, refused};
    let source = include_str!("../tests/numeric-lengths.contract.in");
    for (width, printed) in [
        ("calc(${size} * 1px)", r#"+" * 1px)"+"#),
        ("calc(${size}px + ${size}%)", r#"+"%)"+"#),
        (
            "calc(${size} * (100% - ${gap}px) / ${size} + ${gap}px)",
            "v<=0)throw",
        ),
    ] {
        let (_temp, request) = fixture(&source.replace("calc(${size}px + 25px)", width));
        let site = crate::prepare(&request).unwrap();
        let html = std::str::from_utf8(&site.files["index.html"]).unwrap();
        assert!(html.contains(printed), "{width}");
    }
    for width in [
        "calc(${size}qu + 25px)",
        "calc(${size} + 25px)",
        "calc(${size}${gap}px + 25px)",
        "calc(.${size}px + 25px)",
        "calc(1e${size}px + 25px)",
        "calc(${size}px + 25px",
    ] {
        let (_temp, request) = fixture(&source.replace("calc(${size}px + 25px)", width));
        refused(&request, "width");
    }
}
