import XCTest

final class Observe: XCTestCase {
  @MainActor func testSearchBar() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "PRODUCT_IDENTIFIER")
    app.launch()
    defer { app.terminate() }

    let field = app.searchFields.firstMatch
    let close = app.buttons.matching(NSPredicate(format: "label ==[c] %@", "Close")).firstMatch
    let bar = app.navigationBars["Foods"]
    let save = bar.buttons["Save"]
    let back = bar.buttons["BackButton"]
    func search() {
      field.tap()
      field.typeText("pea")
      XCTAssertEqual(field.value as? String, "pea")
    }

    let title = app.navigationBars["Home"].staticTexts["Home"]
    XCTAssertTrue(title.isHittable)
    field.tap()
    XCTAssertFalse(title.exists)
    close.tap()
    app.buttons["Stacked"].tap()
    search()
    XCTAssertTrue(bar.staticTexts["Foods"].isHittable)
    XCTAssertTrue(back.isHittable)
    save.tap()
    XCTAssertTrue(app.staticTexts["Saved"].exists)
    XCTAssertTrue(save.isHittable)
    field.typeText("s")
    XCTAssertEqual(field.value as? String, "peas")
    close.tap()
    search()
    XCTAssertFalse(save.exists)
    close.tap()
    save.tap()
    search()
    back.tap()
    XCTAssertTrue(title.isHittable)

    app.buttons["Automatic"].tap()
    let bottom = field.frame.midY > app.frame.midY
    field.tap()
    XCTAssertEqual(field.frame.midY > app.frame.midY, bottom)
    XCTAssertTrue(save.isHittable)
    save.tap()
    close.tap()
    XCTAssertEqual(field.frame.midY > app.frame.midY, bottom)
    field.tap()
    XCTAssertEqual(field.frame.midY > app.frame.midY, bottom)
  }
}
