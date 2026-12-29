use super::{observer, simulator};
use exact_apple_tool::{build, Result};
use std::fs;

#[test]
#[ignore = "opens the system share sheet from a fullscreen route on an iOS simulator"]
fn share_from_a_fullscreen_route() -> Result<()> {
    let fixture = tempfile::tempdir().unwrap();
    let dir = fixture.path();
    let entry = dir.join("app.contract");
    fs::write(
        dir.join("app.json"),
        r#"{"app":{"id":"org.example.results","name":"Results"}}"#,
    )
    .unwrap();
    let source = r##"routes nav:
  home "/":
    results "/results" fullscreen
component App:
  mutation outcome as shape string
  action open:
    nav = push(nav, "/results")
  action back:
    nav = back(nav)
  action message:
    send outcome = share(text="12 reviewed")
  action link:
    share(url="https://example.org/results")
  action picture:
    send outcome = share(files=["#chart"])
  view:
    main navigationBack="back" width="100%" height="100%" navigationKey=`${top(nav).id}`:
      for e in stack(nav) key=e.id:
        if e.name == "home":
          column navigationKey=`${e.id}` navigationBar="none" position="absolute" inset=0 padding=80:
            button "Results" press=open testId="open"
        else:
          column navigationKey=`${e.id}` navigationPresentation="fullscreen" navigationBar="none" position="absolute" inset=0 padding=80 gap=20 background-color="#ffffff":
            column id="chart" width=160 height=60 background-color="#ff0000"
            button "Share text" press=message testId="message"
            button "Share link" press=link testId="link"
            button "Share picture" press=picture testId="picture"
            if failed(outcome):
              text "Share refused"
"##;
    fs::write(&entry, source).unwrap();
    let product = build::build_app_from(
        build::Options {
            simulator: true,
            development: true,
            reference: false,
        },
        "share-fullscreen",
        &entry,
    )?;
    let phone = simulator::create_ephemeral_simulator("f3-ios-share-fullscreen", false)?
        .ok_or("no available iOS simulator runtime")?;
    observer::install(&phone.udid, &product.bundle)?;
    let test = r#"
import XCTest

final class ShareTests: XCTestCase {
  @MainActor private func share(_ id: String) -> String {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "BUNDLE_ID")
    app.launch()
    for name in ["open", id] {
      let button = app.buttons[name]
      XCTAssertTrue(button.waitForExistence(timeout: 20), app.debugDescription)
      button.tap()
    }
    let copy = app.descendants(matching: .any)["Copy"].firstMatch
    let refused = app.staticTexts["Share refused"]
    let deadline = Date().addingTimeInterval(20)
    while !copy.exists && !refused.exists && Date() < deadline {
      RunLoop.main.run(until: Date().addingTimeInterval(0.08))
    }
    if refused.exists { return "refused" }
    if copy.exists { return "presented" }
    return app.debugDescription
  }

  @MainActor func testShare() {
    for id in ["message", "picture", "link"] {
      print("SHARE \(id) \(share(id))")
    }
  }
}
"#
    .replace("BUNDLE_ID", &product.identifier);
    let log = observer::observe(&phone.udid, dir, &test, "SHARE ")?;
    for id in ["message", "picture", "link"] {
        assert!(log.contains(&format!("SHARE {id} presented")), "{log}");
    }
    Ok(())
}
