import UIKit

extension SceneContent {
  override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
    direction == .next && host?.turnPage(from: self) == true
  }
}
