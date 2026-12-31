import UIKit

enum SceneScopeAccent: UInt32 { case inherit, auto, rgba }
enum SceneScopeScheme: UInt32 { case inherit, light, dark }
struct ExactSceneColourScope {
  var scheme: UInt32 = 0
  var accent = SceneScopeAccent.rgba.rawValue
  var light: UInt32 = 0x1234_56ff
  var dark: UInt32 = 0xabcd_efff
}
enum Table { case colourscope }
struct Snapshot {
  var outer = ExactSceneColourScope()
  var inner: ExactSceneColourScope?
  func row(_ id: UInt32, _ table: Table) -> ExactSceneColourScope? { id == 2 ? outer : inner }
  func parent(_ id: UInt32) -> Int { id == 1 ? 2 : -1 }
}

@MainActor final class SessionView {
  var snapshot: Snapshot? = Snapshot()
  // Palette
}

final class SurfaceView: UIView {
  let host = SessionView()
  var style = UIUserInterfaceStyle.light
  var contrast = UIAccessibilityContrast.normal
  override var traitCollection: UITraitCollection {
    UITraitCollection(traitsFrom: [
      UITraitCollection(userInterfaceStyle: style),
      UITraitCollection(accessibilityContrast: contrast),
    ])
  }
  func named(_ name: String) -> UInt64 {
    Array(name.utf8).withUnsafeBufferPointer {
      host.surfaceColour(self, 1, .max - 1, $0.baseAddress, $0.count)
    }
  }
  var ink: UInt64 = 0
  var tint: UInt64 = 0
  func turned() {
    ink = host.surfaceColour(self, 1, 3)
    tint = named("tintColor")
  }
}

// Appearance

MainActor.assumeIsolated {
  let view = SurfaceView()
  for style in [UIUserInterfaceStyle.light, .dark] {
    view.style = style
    for contrast in [UIAccessibilityContrast.normal, .high] {
      view.contrast = contrast
      for (name, native) in [
        ("systemTealColor", UIColor.systemTeal), ("secondaryLabelColor", .secondaryLabel),
      ] {
        let colour = native.resolvedColor(with: view.traitCollection)
        var r: CGFloat = 0
        var g: CGFloat = 0
        var b: CGFloat = 0
        var a: CGFloat = 0
        precondition(colour.getRed(&r, green: &g, blue: &b, alpha: &a))
        let actual = view.named(name)
        for (shift, channel) in zip([24, 16, 8, 0], [r, g, b, a]) {
          let byte = Int((min(1, max(0, channel)) * 255).rounded())
          precondition(abs(Int((actual >> shift) & 255) - byte) <= 1, name)
        }
      }
    }
  }
  precondition(view.named("named:Missing") == .max)
  precondition(view.named("unlistedColor") == .max)
  view.style = .light
  view.contrast = .normal
  view.tintColor = .red
  view.turned()
  precondition(view.ink == 0x1234_56ff && view.tint == 0xff00_00ff)
  view.host.snapshot?.outer.light = 0x9876_54ff
  view.turned()
  precondition(view.ink == 0x9876_54ff)
  precondition(view.host.surfaceColour(view, 1, 5) == 0x9876_5433)
  view.host.snapshot?.inner = ExactSceneColourScope(accent: SceneScopeAccent.auto.rawValue)
  let system = view.host.surfaceColour(view, 1, 7)
  precondition(view.host.surfaceColour(view, 1, .max) == system)
  view.host.snapshot = nil
  view.tintColor = .green
  precondition(system == view.host.surfaceColour(view, 1, 7))
  view.host.snapshot = Snapshot()
  view.turned()
  precondition(view.tint == 0x00ff_00ff)
  DispatchQueue.main.async {
    view.tintColor = .blue
    view.tintColorDidChange()
    DispatchQueue.main.async {
      let tint = view.tint
      let previous = view.traitCollection
      view.style = .dark
      view.traitCollectionDidChange(previous)
      DispatchQueue.main.async {
        precondition(tint == (view.ink == 0xabcd_efff ? 0x0000_ffff : 0x00ff_00ff))
        print(view.ink)
        exit(0)
      }
    }
  }
}
dispatchMain()
