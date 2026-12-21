use crate::{component_factories::component_dom, regressions_tests::fixture};

fn source(read: &str) -> String {
    format!(
        r#"routes nav:
  home "/" render=build
  about "/about" render=build
component App:
  state shown = false
  action show:
    shown = true
  view:
    column:
      button "Show" press=show
      if shown:
        text {read}
"#
    )
}

fn alias(read: &str) -> String {
    source(read).replace("  action show:", "  derive history = nav\n  action show:")
}

fn script(source: &str, path: &str, development: bool) -> String {
    let (_temp, mut request) = fixture(source);
    request.development = development;
    let site = crate::prepare(&request).unwrap();
    let file = format!("{}index.html", path.trim_start_matches('/'));
    let html = std::str::from_utf8(&site.files[&file]).unwrap();
    component_dom::extract_scripts(html)
}

fn press(source: &str, start: &str, expected: &str, destination: &str, dev: bool) {
    let setup = r#"(()=>{
const location=new URL('https://example.orgPATH');
const history={replaceState(){},pushState(_,title,url){location.href=new URL(url,location)}};
globalThis.address=location;"#;
    let js = script(source, start, dev).replacen("(()=>{", &setup.replace("PATH", start), 1);
    component_dom::run(
        &js,
        &format!(
            r#"
const assert = require('node:assert/strict');
assert.deepEqual(walk(root), ['Show']);
buttons(root)[0].onclick(ev());
assert.deepEqual(walk(root), ['Show', '{expected}']);
assert.equal(address.pathname, '{destination}');
"#
        ),
    );
}

#[test]
fn reads_top_through_a_router_alias() {
    press(&alias("top(history).name"), "/", "home", "/", false);
}

#[test]
fn reads_top_through_an_inlined_action_local() {
    let app = source("title")
        .replace("  state shown", "  state title = \"before\"\n  state shown")
        .replace(
            "shown = true",
            "shown = true\n    let history = nav\n    title = top(history).name",
        );
    press(&app, "/", "home", "/", false);
}

#[test]
fn reads_selected_tab() {
    press(&source("nav.tab"), "/", "home", "/", false);
}

#[test]
fn reads_tabs() {
    press(&source("nav.tabs.length.toString()"), "/", "1", "/", false);
}

#[test]
fn reads_top_after_navigation() {
    let app = source("top(nav).name").replace(
        "shown = true",
        "shown = true\n    nav = go(nav, \"/about\")",
    );
    for dev in [false, true] {
        press(&app, "/", "about", "/about", dev);
    }
}

#[test]
fn reads_tab_fields_in_a_single_stack_session() {
    let app = source("`${nav.tab} ${nav.tabs.length}`").replace("  about ", "    about ");
    for dev in [false, true] {
        press(&app, "/", "home 1", "/", dev);
    }
}

#[test]
fn a_second_document_binds_its_own_stack_and_tab() {
    let app = alias("`${top(history).name} ${history.tab} ${history.tabs.length} ${depth(nav)} ${stack(nav).length}`");
    press(&app, "/about/", "about home 1 2 2", "/about/", false);
}

#[test]
fn unused_router_reads_and_moves_do_not_change_a_local_script() {
    let baseline = source("\"visible\"");
    let dead = baseline.replace(
        "  action show:",
        r#"  derive history = nav
  derive label = top(history).name
  derive tabs = nav.tabs
  action unused:
    nav = back(nav)
  action show:"#,
    );
    assert_eq!(script(&baseline, "/", false), script(&dead, "/", false));
}
