use super::{ui, Simulator};
use exact_apple_tool::build::{self, Options};
use std::fs;

const APP: &str = r#"routes nav:
  tab home "/" Home
  tab plain "/plain" Plain
  tab long "/long" Long

component App:
  action pick(name: string):
    nav = select(nav, name)
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%" display="flex" flex-direction="column" background-color="Canvas":
      column flex=1 min-height=0 position="relative":
        outlet
      row role="tablist":
        button role="tab" aria-controls="panel-home" aria-selected=(nav.tab == "home") press=pick("home"):
          image "symbol:list"
          text "home"
        button role="tab" aria-controls="panel-plain" aria-selected=(nav.tab == "plain") press=pick("plain"):
          image "symbol:list"
          text "plain"
        button role="tab" aria-controls="panel-long" aria-selected=(nav.tab == "long") press=pick("long"):
          image "symbol:list"
          text "long"

component Home:
  view:
    column position="absolute" inset=0:
      header:
        h1 "Home page"
      text "First tab"

component Plain:
  view:
    column navigationScroll="plain-rows" position="absolute" inset=0 display="flex" flex-direction="column":
      header:
        h1 "Plain page"
      scroll id="plain-rows" testId="plain-rows" flex=1 min-height=0:
        for i in range(60) key=i:
          text `Row ${i}`

component Long:
  view:
    column navigationScroll="long-rows" position="absolute" inset=0 display="flex" flex-direction="column":
      header:
        h1 "Long page"
      list id="long-rows" testId="long-rows" virtualized=true flex=1 min-height=0:
        for i in range(1000) key=i:
          row height=44:
            text `Row ${i}`
"#;

const TEST: &str = r#"import XCTest

final class Observe: XCTestCase {
  @MainActor func testFirstTab() throws {
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    let tabs = app.tabBars.firstMatch
    XCTAssertTrue(tabs.waitForExistence(timeout: 10), app.debugDescription)
    for (name, title) in [("plain", "Plain page"), ("long", "Long page"), ("plain", "Plain page")] {
      tabs.buttons[name].tap()
      let bar = app.navigationBars[title].firstMatch
      XCTAssertTrue(bar.waitForExistence(timeout: 10), app.debugDescription)
      let rows = app.descendants(matching: .any)["\(name)-rows"].firstMatch
      let filled = XCTNSPredicateExpectation(
        predicate: NSPredicate { _, _ in
          abs(rows.frame.minY - bar.frame.maxY) <= 1 && abs(rows.frame.maxY - tabs.frame.minY) <= 1
        }, object: nil)
      XCTAssertEqual(
        XCTWaiter.wait(for: [filled], timeout: 5), .completed,
        "\(name): the rows take \(rows.frame) between \(bar.frame) and \(tabs.frame)")
    }
  }
}
"#;

/// The bars of the tabs are as high, so selecting a tab changes no size.
#[test]
#[ignore = "drives a linked release app on the iOS simulator"]
fn the_first_look_at_a_tab_fills_the_space_between_the_bars() -> exact_apple_tool::Result<()> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let source = dir.path().join("app.contract");
    fs::write(&source, APP).map_err(|e| e.to_string())?;
    let options = Options {
        simulator: true,
        development: false,
        reference: false,
    };
    let name = "first-tab";
    let app = build::build_app_core_from(options, name, &source)?;
    let mut device = Simulator::named_for_automation(&format!("{name}-{}", std::process::id()))?;
    let result = device.install(&app).and_then(|()| {
        let test = TEST.replace("PRODUCT_IDENTIFIER", &app.identifier);
        ui::run_xctest(&device, "testFirstTab", &test)
    });
    let deleted = device.delete();
    result?;
    deleted
}
