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
  override var traitCollection: UITraitCollection { UITraitCollection(userInterfaceStyle: style) }
  var ink: UInt64 = 0
  func turned() { ink = host.surfaceColour(self, 1, 3) }
}

// Appearance

MainActor.assumeIsolated {
  let view = SurfaceView()
  view.tintColor = .red
  view.turned()
  precondition(view.ink == 0x1234_56ff)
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
  let previous = view.traitCollection
  view.style = .dark
  view.traitCollectionDidChange(previous)
  DispatchQueue.main.async {
    print(view.ink)
    exit(0)
  }
}
dispatchMain()
