use super::{build, fs, root, title_growth::ui, Options, Result, Simulator};
use std::collections::BTreeMap;

const PARTS: [&str; 8] = [
    "row", "time", "speed", "caption", "skip", "star", "mode", "note",
];
type Sizes = BTreeMap<String, [f64; 2]>;

/// Read the size of each part of the running app, first pressing the button that sets the limit.
fn sizes(device: &Simulator, app: &str, toggle: bool, reader: &str) -> Result<Sizes> {
    // A simulator can reuse the installed test runner. Keep its source identical across steps.
    let path = build::product_directory("ui-tests").join("testSizes");
    fs::create_dir_all(&path)?;
    let path = path.join("step.json");
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({ "toggle": toggle, "reader": reader }))?,
    )?;
    let source = format!(
        r#"import XCTest
final class Observe: XCTestCase {{
  @MainActor func testSizes() throws {{
    continueAfterFailure = false
    struct Step: Decodable {{
      let toggle: Bool
      let reader: String
    }}
    let file = URL(fileURLWithPath: {path:?})
    let step = try JSONDecoder().decode(Step.self, from: Data(contentsOf: file))
    let app = XCUIApplication(bundleIdentifier: "{app}")
    app.activate()
    let part = {{ (id: String) in app.descendants(matching: .any)[id].firstMatch }}
    XCTAssertTrue(part("toggle").waitForExistence(timeout: 20))
    if step.toggle {{ part("toggle").tap() }}
    XCTAssertTrue(app.staticTexts[step.reader].waitForExistence(timeout: 10))
    var sizes: [String: [Double]] = [:]
    for row in ["limited", "free"] {{
      for name in {PARTS:?} {{
        let frame = part("\(row)-\(name)").frame
        XCTAssertFalse(frame.isEmpty, "\(row)-\(name)")
        sizes["\(row)-\(name)"] = [frame.width, frame.height]
      }}
    }}
    try JSONEncoder().encode(sizes).write(to: file)
  }}
}}"#,
    );
    ui::run_xctest(device, "testSizes", &source)?;
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// UIKit rounds each edge to a pixel. Each part must grow outside the group and match
/// its reference size inside it, within one pixel.
fn compare(a: (&Sizes, &str), b: (&Sizes, &str), grew: bool) {
    for part in PARTS {
        let size = |(sizes, row): (&Sizes, &str)| sizes[&format!("{row}-{part}")];
        let (a, b) = (size(a), size(b));
        if grew {
            assert!(
                a[0] > b[0] + 0.5 || a[1] > b[1] + 0.5,
                "{part}: {a:?} vs {b:?}"
            );
        } else {
            assert!(
                (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5,
                "{part}: {a:?} vs {b:?}"
            );
        }
    }
}

/// Two equal rows, one of them limited to XXXL, show what UIKit draws at each size.
#[test]
#[ignore = "changes the text size of a running app through XCTest"]
fn a_limited_row_stops_at_its_size_while_the_rest_follows_the_reader() -> Result<()> {
    let app = "x-text-size-limit-2";
    let source = tempfile::tempdir_in(root().join("target"))?;
    fs::copy(
        root().join("apps/apple-navigation/app.json"),
        source.path().join("app.json"),
    )?;
    let contract = source.path().join("app.contract");
    fs::write(&contract, include_str!("text_limits.contract"))?;
    let options = Options {
        simulator: true,
        development: false,
        reference: false,
    };
    let product = build::build_app_core_from(options, app, &contract)?;
    fs::create_dir_all(root().join("target/skelios/evidence"))?;
    let mut device = Simulator::named_for_automation(&format!("{app}-{}", std::process::id()))?;
    let result = (|| {
        device.content_size("large")?;
        device.install(&product)?;
        let pid = device.start(&product, &[])?;
        let read = |category: &str, step: &str, reader| {
            device.content_size(category)?;
            let toggle = step != "open";
            let sizes = sizes(&device, &product.identifier, toggle, reader)?;
            let shown = device.screenshot(&format!("text-limit-{category}-{step}.png"))?;
            eprintln!("{category} {step}: {sizes:?} {}", shown.display());
            Ok::<_, exact_apple_tool::Failure>(sizes)
        };
        let large = read("large", "open", "Standard text")?;
        compare((&large, "limited"), (&large, "free"), false);
        let xxxl = read("extra-extra-extra-large", "open", "Standard text")?;
        compare((&xxxl, "limited"), (&xxxl, "free"), false);
        compare((&xxxl, "free"), (&large, "free"), true);
        for category in [
            "accessibility-medium",
            "accessibility-extra-extra-extra-large",
        ] {
            let held = read(category, "open", "Large text")?;
            compare((&held, "limited"), (&xxxl, "free"), false);
            compare((&held, "free"), (&xxxl, "free"), true);
            let freed = read(category, "freed", "Large text")?;
            compare((&freed, "limited"), (&freed, "free"), false);
            let again = read(category, "limited-again", "Large text")?;
            compare((&again, "limited"), (&xxxl, "free"), false);
        }
        device.stop(pid)
    })();
    let deleted = device.delete();
    result?;
    deleted
}

#[test]
#[ignore = "reads a running app's label frames before and after a Dynamic Type change"]
fn scaled_fonts_match_ui_font_metrics_for_a_face_and_its_fallback() -> Result<()> {
    let source = tempfile::tempdir_in(root().join("target"))?;
    fs::copy(
        root().join("apps/apple-navigation/app.json"),
        source.path().join("app.json"),
    )?;
    let contract = source.path().join("app.contract");
    fs::write(
        &contract,
        r#"type Reader = { accessibilityTextSize: bool }

component App:
  resource reader = exactViewport() as shape Reader
  view:
    column align-items="flex-start" font-size=12:
      text "東京駅" font-family="HiraginoSans-W3, serif" lang="ja" font-size="-exact-scaled(20px, -exact-title2)" testId="title"
      text "東京駅" font-family="MissingFace, system-ui" lang="ja" font-size="-exact-scaled(20px, -exact-title2)" testId="fallback"
      text "東京駅" font-family="HiraginoSans-W3, serif" lang="ja" font-size="-exact-scaled(21px, -exact-headline)" testId="headline"
      text (reader.accessibilityTextSize ? "Enlarged" : "Standard")
"#,
    )?;
    let options = Options {
        simulator: true,
        development: false,
        reference: false,
    };
    let product = build::build_app_core_from(options, "scaled-fonts", &contract)?;
    let check = r#"import CoreText
import XCTest

final class Observe: XCTestCase {
  @MainActor func testLarge() throws { try check(.large, "Standard") }
  @MainActor func testAccessibility() throws { try check(.accessibilityMedium, "Enlarged") }

  @MainActor func check(_ category: UIContentSizeCategory, _ marker: String) throws {
    let app = XCUIApplication(bundleIdentifier: "APP_ID")
    app.activate()
    XCTAssertTrue(app.staticTexts[marker].waitForExistence(timeout: 20))
    let traits = UITraitCollection(preferredContentSizeCategory: category)
    for id in ["title", "fallback", "headline"] {
      let style: UIFont.TextStyle = id == "headline" ? .headline : .title2
      let base = try XCTUnwrap(UIFont(name: "HiraginoSans-W3", size: id == "headline" ? 21 : 20))
      let face = id == "fallback" ? UIFont.systemFont(ofSize: 20) : base
      let font = UIFontMetrics(forTextStyle: style).scaledFont(for: face, compatibleWith: traits)
      let language = NSAttributedString.Key(kCTLanguageAttributeName as String)
      let width = ("東京駅" as NSString).size(withAttributes: [.font: font, language: "ja"]).width
      let frame = app.staticTexts[id].firstMatch.frame
      print("UIKIT FIELD \(id) \(font.pointSize) pt, frame \(frame.width), expected \(width)")
      XCTAssertEqual(frame.width, width, accuracy: 0.5, id)
    }
  }
}"#
    .replace("APP_ID", &product.identifier);
    let mut device = Simulator::named_for_automation("scaled-fonts")?;
    let result = (|| {
        device.content_size("large")?;
        device.install(&product)?;
        let pid = device.start(&product, &[])?;
        ui::run_xctest(&device, "testLarge", &check)?;
        device.content_size("accessibility-medium")?;
        ui::run_xctest(&device, "testAccessibility", &check)?;
        device.stop(pid)
    })();
    let deleted = device.delete();
    result?;
    deleted
}
