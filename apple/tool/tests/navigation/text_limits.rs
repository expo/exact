use super::{build, fs, root, title_growth::ui, Options, Result, Simulator};
use std::collections::BTreeMap;

const PARTS: [&str; 4] = ["time", "speed", "skip", "caption"];
type Sizes = BTreeMap<String, [f64; 2]>;

/// Read the size of each part of the running app, first pressing the button that sets the limit.
fn sizes(device: &Simulator, app: &str, toggle: bool, reader: &str) -> Result<Sizes> {
    let out = tempfile::NamedTempFile::new()?;
    let source = format!(
        r#"import XCTest
final class Observe: XCTestCase {{
  @MainActor func testSizes() throws {{
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "{app}")
    app.activate()
    let part = {{ (id: String) in app.descendants(matching: .any)[id].firstMatch }}
    XCTAssertTrue(part("toggle").waitForExistence(timeout: 20))
    if {toggle} {{ part("toggle").tap() }}
    XCTAssertTrue(app.staticTexts["{reader}"].waitForExistence(timeout: 10))
    var sizes: [String: [Double]] = [:]
    for row in ["limited", "free"] {{
      for name in {PARTS:?} {{
        let frame = part("\(row)-\(name)").frame
        sizes["\(row)-\(name)"] = [frame.width, frame.height]
      }}
    }}
    try JSONEncoder().encode(sizes).write(to: URL(fileURLWithPath: {path:?}))
  }}
}}"#,
        path = out.path(),
    );
    ui::run_xctest(device, "testSizes", &source)?;
    Ok(serde_json::from_slice(&fs::read(out.path())?)?)
}

/// Whether two rows have parts of the same size. UIKit moves each edge to a whole pixel, so equal
/// parts at two places can differ by a third of a point.
fn same(a: (&Sizes, &str), b: (&Sizes, &str)) -> bool {
    PARTS.iter().all(|part| {
        let size = |(sizes, row): (&Sizes, &str)| sizes[&format!("{row}-{part}")];
        let (a, b) = (size(a), size(b));
        (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5
    })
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
        assert!(same((&large, "limited"), (&large, "free")));
        let xxxl = read("extra-extra-extra-large", "open", "Standard text")?;
        assert!(same((&xxxl, "limited"), (&xxxl, "free")));
        assert!(!same((&large, "free"), (&xxxl, "free")));
        for category in [
            "accessibility-medium",
            "accessibility-extra-extra-extra-large",
        ] {
            let held = read(category, "open", "Large text")?;
            assert!(same((&held, "limited"), (&xxxl, "free")), "{category}");
            assert!(!same((&held, "free"), (&xxxl, "free")), "{category}");
            let freed = read(category, "freed", "Large text")?;
            assert!(same((&freed, "limited"), (&freed, "free")), "{category}");
            let again = read(category, "limited-again", "Large text")?;
            assert!(same((&again, "limited"), (&xxxl, "free")), "{category}");
        }
        device.stop(pid)
    })();
    let deleted = device.delete();
    result?;
    deleted
}
