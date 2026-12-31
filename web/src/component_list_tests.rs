use super::{apart, CALLS};
use crate::component_factories::{component_dom, tests};

/// `select` reads nothing of its row, so an unchanged card keeps its bindings when the rows move.
/// `mark` reads the card that passes it on, so each card gives `Mark` its own function.
#[test]
fn a_moved_row_keeps_a_callback_that_reads_no_local_value() {
    let source = r#"component App:
  state names = ["a", "b", "c", "d"]
  state picked = ""
  action select(name: string):
    picked = `${picked}${name}`
  action rotate:
    names = names.slice(1, names.length).concat(names.slice(0, 1))
  view:
    column:
      button "Next" press=rotate
      text `picked ${picked}`
      for name in names key=name:
        Card(name=name, pick=select)
        Card(name=name, pick=select)
component Card(name: string, pick: action(string)):
  state marked = false
  action mark:
    marked = !marked
    pick(name)
  view:
    column:
      Mark(label=(marked ? "Marked" : name), tap=mark)
      Mark(label=name, tap=mark)
component Mark(label: string, tap: action):
  view:
    row:
      button label press=tap
"#;
    let page = tests::component_page(CALLS, source);
    let js = component_dom::extract_scripts(&page);
    let patch = "function patch(parent,rows){";
    assert_eq!(js.matches(patch).count(), 1);
    component_dom::run(
        &js.replace(patch, &format!("{patch}globalThis.patches++;")),
        r#"
const assert = require('node:assert/strict');
const press = at => { globalThis.patches = 0; buttons(root)[at].onclick(ev()); return patches; };
press(3);
assert.deepEqual(walk(root).slice(1, 6), ['picked a', 'a', 'a', 'Marked', 'a']);
// The root, its column and the scripts of the page. No card is drawn again.
const moved = press(0);
assert(moved < 8, `${moved} patches`);
assert.deepEqual(walk(root).slice(-4), ['a', 'a', 'Marked', 'a']);
press(1);
press(16);
assert.equal(walk(root)[1], 'picked aba');
"#,
    );
}

/// The callbacks bind their own arguments and call one copy of the action. The button that runs
/// the action itself calls that copy too.
#[test]
fn callbacks_with_their_own_arguments_share_the_action() {
    let source = r#"component App:
  state names = ["a", "b"]
  state picked = ""
  action pick(from: string, name: string):
    picked = `${picked} picked ${name} from the display case of ${from};`
  view:
    column:
      text picked
      button "Own" press=pick("App", "own")
      for name in names key=name:
        Card(name=name, choose=pick(name))
        Card(name=name, choose=pick("shop"))
component Card(name: string, choose: action(string)):
  view:
    row:
      button name press=choose(name)
"#;
    for development in [false, true] {
        let (dir, result) = crate::tests::build_app(CALLS, source, development);
        assert_eq!(result.exit_code, 0, "{result:?}");
        let page = std::fs::read_to_string(dir.path().join("out/index.html")).unwrap();
        let js = component_dom::extract_scripts(&page);
        assert_eq!(js.matches("from the display case of").count(), 1);
        if development {
            continue;
        }
        component_dom::run(
            &js,
            r#"
const assert = require('node:assert/strict');
for (const at of [0, 3, 4]) buttons(root)[at].onclick(ev());
const from = (name, place) => ` picked ${name} from the display case of ${place};`;
assert.equal(walk(root)[0], from('own', 'App') + from('b', 'b') + from('b', 'shop'));
"#,
        );
    }
}

/// A large callback that reads its row leaves its body outside the view, even with one use. One
/// that reads nothing of its view is passed by name, with no second function around it.
#[test]
fn a_large_callback_stays_out_of_the_view() {
    let padding = |letter: &str| letter.repeat(crate::chunk_api::HOIST_THRESHOLD_BYTES);
    let (long, other) = (padding("x"), padding("y"));
    let source = format!(
        r#"component App:
  state names = ["a", "b"]
  state picked = ""
  action pick(from: string, name: string):
    picked = name == "" ? "{long}" : `${{from}}:${{name}}`
  action only(name: string):
    picked = name == "" ? "{other}" : `only:${{name}}`
  view:
    column:
      text picked
      for name in names key=name:
        Card(name=name, choose=pick(name))
        Card(name=name, choose=only)
component Card(name: string, choose: action(string)):
  view:
    row:
      button name press=choose(name)
"#
    );
    let page = tests::component_page(CALLS, &source);
    let js = component_dom::extract_scripts(&page);
    let spans = tests::collect_function_spans(&js);
    crate::chunk_api::check_chunk_ratchets(js.len(), &spans).unwrap();
    let before = &js[..js.find(&other).unwrap()];
    let (_, only) = before.rsplit_once("function ").unwrap();
    let (name, _) = only.split_once('(').unwrap();
    assert!(js.contains(&format!("[{name}]")), "{name}");
    component_dom::run(
        &js,
        r#"
const assert = require('node:assert/strict');
for (const [at, text] of [[2, 'b:b'], [3, 'only:b'], [0, 'a:a']]) {
  buttons(root)[at].onclick(ev());
  assert.equal(walk(root)[0], text);
}
"#,
    );
}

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
    let shared = tests::component_page(CALLS, &source);
    let copied = tests::component_page(CALLS, &apart(&source, "Feed"));
    assert_eq!(shared.matches("..._c0(").count(), 10);
    assert!(!copied.contains("function _c"));
    assert!(shared.len() < copied.len());
    component_dom::run(
        &component_dom::extract_scripts(&shared),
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
        let shared = tests::component_page(CALLS, &source);
        let copied = tests::component_page(CALLS, &apart(&source, "Feed"));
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
