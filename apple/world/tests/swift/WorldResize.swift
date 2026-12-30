// Drive WorldView's layout with separate model and presentation bounds.
import CoreGraphics
import Foundation

class View {
  func layoutSubviews() {}
}

final class Layer {
  var bounds = CGRect.zero
  var contentsScale: CGFloat = 1
  var animating = true
  func presentation() -> Layer? { self }
  func animation(forKey key: String) -> Int? { animating && key == "bounds.size" ? 1 : nil }
}

final class UIUpdateLink {
  var requiresContinuousUpdates = false
  var isEnabled = false
  let tick: (UIUpdateLink, Int) -> Void
  init(view: World, action: @escaping (UIUpdateLink, Int) -> Void) {
    tick = action
    view.link = self
  }
}

final class World: View {
  struct Screen { let scale: CGFloat = 3 }
  struct Window { let screen = Screen() }
  struct Traits { let displayScale: CGFloat = 1 }
  let window: Window? = Window()
  let traitCollection = Traits()
  var handle: Int?
  let failure: String? = nil
  let layer = Layer()
  var metalLayer: Layer { layer }
  var bounds = CGRect.zero
  var link: UIUpdateLink?
  var sizes: [[UInt32]] = []
  func pushSafeArea() {}
  func exact_world_resize(_ handle: Int, _ w: UInt32, _ h: UInt32, _ scale: Float) {
    sizes.append([w, h])
  }
  enum Mode { case scaleToFill, scaleAspectFit }
  var isShader = false
  var ratio: CGFloat = 1
  var contentMode: Mode = .scaleAspectFit
  func mountIfNeeded() {
    // Prepare drawable
    handle = 1
  }
  // WorldView layout
}

for ratio in [1.0, 0.5] {
  let canvas = World()
  canvas.isShader = true
  canvas.ratio = ratio
  canvas.layer.animating = false
  canvas.bounds.size = CGSize(width: 200, height: 100)
  canvas.mountIfNeeded()
  guard canvas.contentMode == .scaleToFill, canvas.metalLayer.contentsScale == 3 * ratio
  else { exit(4) }
  canvas.layoutSubviews()
  guard canvas.sizes.isEmpty else { exit(5) }
}

let world = World()
world.mountIfNeeded()
guard world.contentMode == .scaleAspectFit else { exit(6) }
world.bounds.size = CGSize(width: 402, height: 874)
world.layer.bounds.size = CGSize(width: 874, height: 402)
world.layoutSubviews()
guard world.sizes == [[2622, 1206]], let link = world.link, link.isEnabled,
  link.requiresContinuousUpdates
else { exit(1) }
world.layer.bounds.size = CGSize(width: 773, height: 503)
link.tick(link, 0)
link.tick(link, 1)
guard world.sizes == [[2622, 1206], [2319, 1509]] else { exit(2) }
// A cancelled animation can leave a stale presentation layer.
world.layer.animating = false
link.tick(link, 2)
guard world.sizes.last == [1206, 2622], !link.isEnabled else { exit(3) }
