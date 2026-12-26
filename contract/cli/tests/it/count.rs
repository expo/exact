//! `Count` of `exact:content` (LLP 1084 D4): the number at the end of a link's row.

use crate::exact_runner::{DataError, DataSource, Frame, Kernel, Offer, Runner, Value};
use exact_kernel_style::{style::roles::role, ColorValue, PropId, StyleId};
use std::path::Path;

struct NoData;
impl DataSource for NoData {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
}

/// `rows` in a section of an inset-grouped list, and `more` after the list.
fn app(rows: &str, more: &str) -> String {
    let indent = |text: &str, by: &str| {
        let lines = text.lines().map(|line| format!("{by}{line}\n"));
        lines.collect::<String>()
    };
    format!(
        "use Badge, Count from \"exact:content\"\ncomponent App\n  state on = true\n  action flip\n    on = !on\n  view\n    column testId=\"root\"\n      list listStyle=\"inset-grouped\" flex=1\n        section\n{}{}",
        indent(rows, "          "),
        indent(more, "      ")
    )
}

/// What `exact check` refuses on `host`, with the text at each place.
fn refused(source: &str, host: Option<&str>) -> Vec<(String, String)> {
    let report = contract::CompileSession::new().check_path_source_for_target(
        Path::new("app.contract"),
        source,
        host,
    );
    let errors = report
        .diagnostics
        .iter()
        .filter(|d| d.error.id == "lower-count");
    let found: Vec<_> = errors
        .map(|d| {
            let span = d.error.span;
            let line = source.lines().nth(span.line as usize - 1).unwrap();
            let at = &line[span.col as usize - 1..];
            (at.to_owned(), d.error.message.clone())
        })
        .collect();
    assert_eq!(report.ok, found.is_empty(), "{host:?}: {source}");
    found
}

#[test]
fn the_title_gives_way_and_the_count_keeps_its_digits() {
    let rows = r#"link href="/long" testId="long"
  image "symbol:star" alt=""
  text "Notes about the garden"
  Count(value=128)
link href="/none" testId="none"
  text "Tasks"
  Count(value=0)
link href="/plain" testId="plain"
  text "Tasks"
link href="/lines" testId="lines"
  column flex=1 min-width=0
    text "Notes"
    text "Garden"
  Count(value=7)
  image "symbol:forward-chevron" alt=""
link href="/pair" testId="pair"
  dl
    dt
      text "Notes"
    dd
      text "Shared"
  Count(value=9)
link href="/badge" testId="badge"
  text "Drafts" flex=1 min-width=0
  Badge(label="0", tint=none)"#;
    let source = app(rows, "");
    let plan = contract::compile_path_source(Path::new("app.contract"), &source).unwrap();
    let mut runner = Runner::boot(
        plan,
        NoData,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let mut digits = Vec::new();
    for width in [600.0, 260.0, 200.0] {
        let kernel = runner.kernel_mut();
        let root = kernel
            .node_by_key(kernel.find_by_test_id("root")[0])
            .unwrap()
            .id;
        kernel
            .compute_layout(root, Offer::definite(width, 800.0))
            .unwrap();
        let kernel = runner.kernel();
        let parts = |id: &str| {
            let row = kernel.node_by_key(kernel.find_by_test_id(id)[0]).unwrap();
            let children = row
                .children()
                .into_iter()
                .map(|id| kernel.node(id).unwrap());
            children.collect::<Vec<_>>()
        };
        let end = |frame: &Frame| frame.x + frame.width;
        let long = parts("long");
        let [_, title, count, chevron] = long.as_slice() else {
            panic!("a symbol, a title, a count and a chevron: {}", long.len())
        };
        assert_eq!(count.props.str(PropId::Text), Some("128"));
        assert_eq!(
            count.style.text_color,
            ColorValue::Role(role("-exact-secondary-label").unwrap())
        );
        assert!(end(&title.frame) <= count.frame.x, "{width}");
        assert!(end(&count.frame) <= chevron.frame.x, "{width}");
        assert!(title.style.mask.has(StyleId::TextOverflow));
        digits.push(count.frame.width);
        // One line each, so the row has the height of any other.
        let height = |id: &str| {
            let key = kernel.find_by_test_id(id)[0];
            kernel.node_by_key(key).unwrap().frame.height
        };
        assert_eq!(height("long"), height("plain"), "{width}");
        // Zero is a row without a count, not one with an empty box.
        let frames = |id| {
            parts(id)
                .iter()
                .map(|n| (n.frame.x, n.frame.width))
                .collect::<Vec<_>>()
        };
        assert_eq!(frames("none"), frames("plain"), "{width}");
        assert_eq!(parts("none").len(), 2);
        assert_eq!(parts("lines").len(), 3);
        assert_eq!(parts("lines")[1].props.str(PropId::Text), Some("7"));
        let pair = parts("pair");
        assert_eq!(
            pair.len(),
            3,
            "a title with its value, a count and a chevron"
        );
        assert_eq!(pair[1].props.str(PropId::Text), Some("9"));
        let mut badge = parts("badge").remove(1);
        while let Some(inner) = badge.children().first() {
            badge = kernel.node(*inner).unwrap();
        }
        assert_eq!(badge.props.str(PropId::Text), Some("0"));
    }
    assert!(digits.iter().all(|width| *width == digits[0]), "{digits:?}");
}

#[test]
fn a_host_without_the_count_refuses_each_call_and_says_what_works() {
    let source = app(
        "link href=\"/a\"\n  text \"A\"\n  Count(value=3)\nNavRow(title=\"B\")\nNavRow(title=\"C\")",
        "",
    ) + "component NavRow\n  props\n    title: string\n  view\n    link href=\"/b\"\n      text title\n      Count(value=4)\n";
    for host in [None, Some("web"), Some("android")] {
        assert_eq!(refused(&source, host), [], "{host:?}");
    }
    for host in ["ios", "macos", "linux", "windows"] {
        let found = refused(&source, Some(host));
        assert_eq!(found.len(), 2, "{host}: {found:?}");
        for (at, message) in &found {
            assert!(at.starts_with("Count"), "{at}");
            assert!(message.starts_with("`Count` works on web and Android."));
        }
        // The row that the refusal names.
        let written = app(
            "link href=\"/a\"\n  text \"A\"\n  if on\n    text \"3\"\n  image \"symbol:forward-chevron\" alt=\"\"",
            "",
        );
        assert_eq!(refused(&written, Some(host)), []);
    }
}

#[test]
fn a_count_stands_after_the_title_of_a_links_row() {
    for row in [
        "link href=\"/a\"\n  text \"A\"\n  Count(value=3)",
        "link href=\"/a\"\n  text \"A\"\n  Count(value=3)\n  image \"symbol:forward-chevron\" alt=\"\"",
        "link href=\"/a\" requires=\"value-row\"\n  text \"A\"\n  text \"B\"\n  Count(value=3)",
        "for i in range(2) key=i\n  link href=\"/a\"\n    text \"A\"\n    if on\n      Count(value=i)",
        "link href=\"/a\"\n  text \"A\"\n  if on\n    Count(value=3)\n  else\n    Count(value=4)",
    ] {
        assert_eq!(refused(&app(row, ""), None), [], "{row}");
    }
    for (row, more) in [
        ("row\n  text \"A\"\n  Count(value=3)", ""),
        ("button press=flip\n  text \"A\"\n  Count(value=3)", ""),
        ("link href=\"/a\"\n  Count(value=3)", ""),
        ("link href=\"/a\"\n  Count(value=3)\n  text \"A\"", ""),
        ("link href=\"/a\"\n  text \"A\"\n  Count(value=3)\n  text \"B\"", ""),
        ("link href=\"/a\"\n  row\n    text \"A\"\n    Count(value=3)", ""),
        (
            "link href=\"/a\" display=\"flex\" flex-direction=\"column\"\n  text \"A\"\n  Count(value=3)",
            "",
        ),
        ("text \"A\"", "Count(value=3)"),
        ("text \"A\"", "link href=\"/a\"\n  text \"A\"\n  Count(value=3)"),
    ] {
        let found = refused(&app(row, more), None);
        assert_eq!(found.len(), 1, "{row}\n{more}: {found:?}");
        assert!(found[0].0.starts_with("Count"), "{found:?}");
        assert!(found[0].1.starts_with("Put `Count` directly in a `link`"));
    }
}
