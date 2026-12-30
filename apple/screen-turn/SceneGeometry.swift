import UIKit

extension GeometryScene {
  @available(iOS 26.0, *)
  func windowScene(
    _ windowScene: UIWindowScene,
    didUpdateEffectiveGeometry previousEffectiveGeometry: UIWindowScene.Geometry
  ) {
    resampleOrientation()
  }

  func windowScene(
    _ windowScene: UIWindowScene, didUpdate previousCoordinateSpace: UICoordinateSpace,
    interfaceOrientation previousInterfaceOrientation: UIInterfaceOrientation,
    traitCollection previousTraitCollection: UITraitCollection
  ) {
    resampleOrientation()
  }
}

extension SceneDelegate {
  func resampleOrientation() {
    guard let screen = window?.rootViewController as? ScreenController else { return }
    screen.sessions.forEach(resampleScreen)
  }
}
