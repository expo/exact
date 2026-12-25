#[path = "../navigation_forms/observer.rs"]
mod observer;

use exact_apple_tool::{build, simulator::Simulator, Result};
use std::fs;

const APP: &str = r#"
use hasDefinition, lookUp from "@exact/dictionary"

routes nav:
  tab home "/":
    card "/card"

component App:
  state looks = 0
  state leaving = false
  mutation known as shape bool
  mutation shown as shape bool then closed
  action open:
    nav = push(nav, "/card")
    send known = hasDefinition(term="ephemeral")
  action define:
    send shown = lookUp(term="ephemeral")
  action closed:
    looks = looks + 1
  action defineAndLeave:
    leaving = true
    send shown = lookUp(term="ephemeral")
  action leave:
    leaving = false
    nav = back(nav)
  task away when leaving:
    after(8000, leave)
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` flex=1 min-height=0 width="100%":
          if e.name == "home":
            button "Open" press=open testId="open"
          else:
            text (looks == 0 ? "Not closed" : `Closed ${looks}`) testId="closed"
            text (pending(known) ? "Searching" : (known ?? false) ? "Has a definition" : "Has none") testId="known"
            button "Look up" press=define testId="define"
            button "Look up, then leave" press=defineAndLeave testId="leave"
"#;

const OBSERVER: &str = r#"
import XCTest

final class DictionaryTests: XCTestCase {
  func testLookUp() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    let open = app.buttons["open"]
    XCTAssertTrue(open.waitForExistence(timeout: 20), app.debugDescription)
    open.tap()
    let answer = NSPredicate(format: "identifier == 'known' AND label BEGINSWITH 'Has'")
    XCTAssertTrue(
      app.staticTexts.matching(answer).firstMatch.waitForExistence(timeout: 20),
      app.debugDescription)
    let close = app.navigationBars["ephemeral"].buttons.firstMatch

    app.buttons["define"].tap()
    XCTAssertTrue(close.waitForExistence(timeout: 20), app.debugDescription)
    XCTAssertTrue(app.staticTexts["Not closed"].exists, app.debugDescription)
    close.tap()
    XCTAssertTrue(
      app.staticTexts["Closed 1"].waitForExistence(timeout: 10), app.debugDescription)

    app.buttons["leave"].tap()
    XCTAssertTrue(close.waitForExistence(timeout: 7), app.debugDescription)
    XCTAssertTrue(close.waitForNonExistence(timeout: 20), app.debugDescription)
    XCTAssertTrue(open.waitForExistence(timeout: 10), app.debugDescription)
    XCTAssertTrue(open.isHittable, app.debugDescription)
  }
}
"#;

#[test]
#[ignore = "opens the system dictionary of an owned iOS simulator"]
fn the_system_dictionary_closes_with_its_route() -> Result<()> {
    let app = tempfile::tempdir()?;
    let source = app.path().join("app.contract");
    fs::write(&source, APP)?;
    fs::write(
        app.path().join("app.json"),
        r#"{"app":{"id":"org.example.words","name":"Words"},"packages":["@exact/dictionary"]}"#,
    )?;
    let product = build::build_app_from(
        build::Options {
            simulator: true,
            development: false,
            reference: false,
        },
        "dictionary",
        &source,
    )?;
    let mut device = Simulator::fresh_named("dictionary")?;
    observer::install(&device.id, &product.bundle)?;
    let test = OBSERVER.replace("BUNDLE_ID", &product.identifier);
    observer::observe(&device.id, app.path(), &test, "DictionaryTests")?;
    device.delete()
}
