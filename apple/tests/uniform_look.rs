//! `uniformLook` reuses the last look while the scene revision, window and traits stay the same,
//! and resolves it again when appearance, window, or scene revision changes. A macOS `swiftc` runs
//! the UIKit look helpers from `apple/uniform/` against stand-ins for UIKit's types.
#![cfg(target_os = "macos")]

mod screen;
use screen::compile_and_run;

const PAGES: &str = include_str!("../uniform/Pages.swift");
const UIKIT_PAGES: &str = include_str!("../uniform/UIKitPages.swift");

fn extract(source: &str, from: &str, to: &str) -> String {
    let start = source
        .find(from)
        .unwrap_or_else(|| panic!("missing {from}"));
    let tail = &source[start..];
    let end = tail.find(to).unwrap_or_else(|| panic!("missing {to}"));
    tail[..end].to_owned()
}

const HARNESS: &str = r#"
import Foundation
import CoreGraphics

enum UIUserInterfaceStyle: Int { case light = 1, dark = 2 }

final class UITraitCollection: NSObject {
  let displayScale: CGFloat
  let userInterfaceStyle: UIUserInterfaceStyle
  init(scale: CGFloat = 2, style: UIUserInterfaceStyle = .light) {
    self.displayScale = scale
    self.userInterfaceStyle = style
  }
}

final class UIColor: NSObject {
  static var resolveCalls = 0
  let resolver: (UITraitCollection) -> (CGFloat, CGFloat, CGFloat, CGFloat)
  let rgba: (CGFloat, CGFloat, CGFloat, CGFloat)?
  init(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat) {
    self.rgba = (r, g, b, a)
    self.resolver = { _ in (r, g, b, a) }
  }
  init(dynamic: @escaping (UITraitCollection) -> (CGFloat, CGFloat, CGFloat, CGFloat)) {
    self.rgba = nil
    self.resolver = dynamic
  }
  func resolvedColor(with traits: UITraitCollection) -> UIColor {
    UIColor.resolveCalls += 1
    let c = resolver(traits)
    return UIColor(c.0, c.1, c.2, c.3)
  }
  func getRed(_ r: UnsafeMutablePointer<CGFloat>, green g: UnsafeMutablePointer<CGFloat>,
              blue b: UnsafeMutablePointer<CGFloat>, alpha a: UnsafeMutablePointer<CGFloat>) -> Bool {
    guard let c = rgba else { return false }
    r.pointee = c.0; g.pointee = c.1; b.pointee = c.2; a.pointee = c.3
    return true
  }
}

final class UIWindow: NSObject {}

@MainActor class UIView: NSObject {
  static var superviewWalks = 0
  weak var window: UIWindow?
  private weak var _superview: UIView?
  var superview: UIView? {
    UIView.superviewWalks += 1
    return _superview
  }
  var traitCollection = UITraitCollection()
  var backgroundColor: UIColor?
  func addSubview(_ child: UIView) {
    child._superview = self
    child.window = self.window
  }
}

@MainActor final class SessionView: UIView {}

@main struct Check {
  @MainActor static func main() {
    func check<T: Equatable>(_ got: T, _ wanted: T, line: UInt = #line) {
      guard got != wanted else { return }
      print("line \(line): got \(got), wanted \(wanted)")
      exit(1)
    }

    let win1 = UIWindow()
    let win2 = UIWindow()
    let host = SessionView()
    host.window = win1
    host.backgroundColor = UIColor { $0.userInterfaceStyle == .dark ? (0, 0, 0, 1) : (1, 1, 1, 1) }
    let mid = UIView()
    let leaf = UIView()
    host.addSubview(mid)
    mid.addSubview(leaf)

    let light = UITraitCollection(scale: 2, style: .light)
    let dark = UITraitCollection(scale: 2, style: .dark)
    let scale3 = UITraitCollection(scale: 3, style: .light)
    host.traitCollection = light
    mid.traitCollection = light
    leaf.traitCollection = light

    // 1. First call walks the hierarchy and resolves light ground (#ffffffff).
    let look1 = uniformLook(host, leaf, 1, nil)
    check(look1.dark, false)
    check(look1.scale, 2)
    check(look1.ground, 0xffff_ffff)
    let resolvesAfter1 = UIColor.resolveCalls
    let walksAfter1 = UIView.superviewWalks
    check(resolvesAfter1, 1)
    check(walksAfter1 > 0, true)

    // 2. Repeated scroll refreshes with same revision, window and traits hit cache (0 walks, 0 resolves).
    var last: UniformLook? = look1
    for _ in 0..<10 {
      last = uniformLook(host, leaf, 1, last)
    }
    check(UIColor.resolveCalls, resolvesAfter1)
    check(UIView.superviewWalks, walksAfter1)
    check(last?.ground, 0xffff_ffff)

    // 3. Appearance change (light -> dark) produces a new trait collection and redraws with dark ground (#000000ff).
    host.traitCollection = dark
    mid.traitCollection = dark
    leaf.traitCollection = dark
    let lookDark = uniformLook(host, leaf, 1, last)
    check(lookDark.dark, true)
    check(lookDark.ground, 0x0000_00ff)
    check(UIColor.resolveCalls, resolvesAfter1 + 1)

    // 4. Display scale change (new trait collection) invalidates and updates scale.
    host.traitCollection = scale3
    mid.traitCollection = scale3
    leaf.traitCollection = scale3
    let look3x = uniformLook(host, leaf, 1, lookDark)
    check(look3x.scale, 3)
    check(look3x.dark, false)
    check(look3x.ground, 0xffff_ffff)

    // 5. Scene revision change re-reads background colour even with unchanged traits/window.
    host.backgroundColor = UIColor(0, 1, 0, 1)
    let lookRev2 = uniformLook(host, leaf, 2, look3x)
    check(lookRev2.ground, 0x00ff_00ff)

    // 6. Moving to another window re-resolves ground.
    leaf.window = win2
    host.backgroundColor = UIColor(0, 0, 1, 1)
    let lookWin2 = uniformLook(host, leaf, 2, lookRev2)
    check(lookWin2.ground, 0x0000_ffff)
  }
}
"#;

fn run_probe(tag: &str, uikit_slice: &str) -> std::process::Output {
    let look_types = &PAGES[PAGES.find("struct UniformLook").unwrap()..];
    let source = format!("{HARNESS}\n{look_types}\n{uikit_slice}\n");
    compile_and_run(
        tag,
        &[("UniformLookCheck.swift", &source)],
        &["-parse-as-library"],
    )
}

#[test]
fn uniform_look_caches_during_scroll_and_recomputes_on_appearance_window_or_revision_change() {
    let slice = extract(
        UIKIT_PAGES,
        "@MainActor func uniformLook(",
        "extension ExactScenePaint",
    );
    let output = run_probe("uniform-look", &slice);
    let log = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stdout:\n{log}\nstderr:\n{err}");

    // Seeded refusal: dropping the traits check breaks the appearance-change check.
    let stale_traits = slice.replace(", last.traits === traits", "");
    assert_ne!(stale_traits, slice);
    assert!(
        !run_probe("uniform-look-stale-traits", &stale_traits)
            .status
            .success(),
        "seeded stale traits must be refused"
    );

    // Seeded refusal: dropping the revision check breaks the revision-change check.
    let stale_rev = slice.replace("last.revision == revision, ", "");
    assert_ne!(stale_rev, slice);
    assert!(
        !run_probe("uniform-look-stale-rev", &stale_rev)
            .status
            .success(),
        "seeded stale revision must be refused"
    );
}
