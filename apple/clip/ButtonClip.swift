import UIKit

extension SceneButton {
  override var accessibilityFrame: CGRect {
    get {
      guard hasLeafClip(self) else { return super.accessibilityFrame }
      return UIAccessibility.convertToScreenCoordinates(bounds, in: self)
    }
    set { super.accessibilityFrame = newValue }
  }

  override func accessibilityActivate() -> Bool {
    guard hasLeafClip(self) else { return super.accessibilityActivate() }
    return activateClippedButton(self)
  }
}
