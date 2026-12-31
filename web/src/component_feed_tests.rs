use super::super::component_dom;
use super::{apart, component_page, extract_scripts, CALLS};

#[test]
fn ten_virtual_lists_share_one_factory() {
    let calls: String = (0..10)
        .map(|i| format!("      Feed(id=\"f{i}\")\n"))
        .collect();
    let source = format!(
        r#"component App:
  view:
    column:
{calls}component Feed(id: string):
  state selected = -1
  action pick(item: number):
    selected = item
  view:
    list id=id height=90 listStyle="none" virtualized=true estimated-item-height=30:
      for item in range(100) key=item:
        button press=pick(item) height=30 appearance="none" testId=`${{id}}-${{item}}`:
          text `${{item}} ${{selected}}`
"#
    );
    let shared = component_page(CALLS, &source);
    let copied = component_page(CALLS, &apart(&source, "Feed"));
    assert_eq!(shared.matches("..._c0(").count(), 10);
    assert!(!copied.contains("function _c"));
    assert!(shared.len() < copied.len());
    component_dom::run(
        &extract_scripts(&shared),
        r#"
const assert = require('node:assert/strict');
const feeds = root.children.at(-1).children;
for (const feed of feeds) Object.assign(feed, {clientHeight: 90, scrollTop: 0});
frame(1);
buttons(feeds[0])[1].onclick(ev());
frame(2);
buttons(feeds[9])[2].onclick(ev());
frame(3);
assert.deepEqual(feeds.map(feed => walk(feed)[0]), ['0 1', ...Array(8).fill('0 -1'), '0 2']);
"#,
    );
}

/// Each call of a shared feed opens with the rows that its own height shows.
#[test]
fn feeds_with_a_height_from_the_call_share_one_factory() {
    let page = |size: &str, heights: &[&str]| {
        let calls = heights.iter().map(|h| format!("      Feed(h={h})\n"));
        let source = format!(
            r#"style fill:
  flex=1
  min-height=0
component App:
  state wide = false
  action widen:
    wide = !wide
  view:
    column height=600:
      button "Widen" press=widen
{}component Feed(h: {}):
  view:
    list listStyle="none" virtualized=true {size} estimated-item-height=44:
      for item in range(100) key=item:
        text `row ${{item}}` height=44
"#,
            calls.collect::<String>(),
            if heights[0].starts_with(['"', '(']) {
                "string"
            } else {
                "number"
            },
        );
        let shared = component_page(CALLS, &source);
        let copied = component_page(CALLS, &apart(&source, "Feed"));
        assert_eq!(shared.matches("..._c0(").count(), heights.len(), "{source}");
        assert!(!copied.contains("function _c"), "{source}");
        let rows = |page: &str| page.matches("data-window-item=").count();
        assert_eq!(rows(&shared), rows(&copied), "{source}");
        assert!(
            shared.len() < copied.len(),
            "{} {}",
            shared.len(),
            copied.len()
        );
        shared
    };
    page("height=h", &["88", "132", "440", "88"]);
    page("height=\"100%\"", &["88"; 4]);
    page("flex=1 min-height=0", &["88"; 4]);
    page("class=fill", &["88"; 4]);
    for size in ["height=h", "height=h max-height=\"none\""] {
        page(size, &["\"\"", "\"unset\"", "\"88px\"", "\"\""]);
    }
    page(
        "height=(h == \"88px\" ? \"90px\" : h)",
        &["\"88px\"", "\"132px\"", "\"40vh\"", "\"88px\""],
    );
    let shared = page(
        "height=h",
        &[
            "\"88px\"",
            "\"25%\"",
            "(wide ? \"132px\" : \"40vh\")",
            "\"88px\"",
        ],
    );
    // A page writes only the heights that some call can pass.
    for css in ["height:88px", "height:25%", "height:132px", "height:40vh"] {
        assert!(shared.contains(css), "{css}");
    }
}
