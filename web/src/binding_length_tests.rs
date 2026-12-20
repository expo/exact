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
    use crate::regressions_tests::{fixture, refused};
    let page = |view: &str| {
        let source = format!("component App:\n  state n = 2\n  action more:\n    n = n + 1\n  view:\n    column:\n      button \"More\" press=more\n      {view}\n");
        fixture(&source)
    };
    for (view, printed) in [
        (
            "text \"A\" line-height=n",
            r#"('line-height:'+((v)=>{if(!Number.isFinite(v)||v<0)"#,
        ),
        ("text \"A\" line-height=`${n}px`", "})(s0)+'px;'"),
        (
            "view width=4 aspect-ratio=`${n} / 1`",
            r#"})(s0)+" / 1"+';'"#,
        ),
        (
            "view transform-origin=`${n}px 1px`",
            "Invalid transform-origin",
        ),
        (
            "svg width=9 height=9:\n        circle cx=n cy=1 r=n",
            r#"('r:'+((v)=>{if(!Number.isFinite(v)||v<0)"#,
        ),
    ] {
        let (_temp, request) = page(view);
        let site = crate::prepare(&request).unwrap_or_else(|f| panic!("{view}: {f:?}"));
        let html = std::str::from_utf8(&site.files["index.html"]).unwrap();
        assert!(html.contains(printed), "{view}");
    }
    for view in [
        "view width=4 aspect-ratio=`${n} / ${n} / 1`",
        "view transform-origin=`${n}em 1px`",
    ] {
        let (_temp, request) = page(view);
        refused(&request, "needs numeric slots in a fixed template");
    }
}
