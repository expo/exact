import AppKit
import ExactAppModules

final class Card: NSView {
  override var isFlipped: Bool { true }
  var title = "" {
    didSet {
      setAccessibilityLabel(title)
      attach()
    }
  }
  var children: [ExactSlotted] = [] { didSet { attach() } }
  private func attach() {
    guard title != "Waiting" else { return }
    for child in children where child.view.superview !== self { addSubview(child.view) }
    needsLayout = true
  }

  override func layout() {
    super.layout()
    guard title != "Waiting" else { return }
    var top: CGFloat = 20
    for child in children {
      let size = child.view.sizeThatFits(CGSize(width: bounds.width - 40, height: 0))
      child.view.frame = CGRect(origin: CGPoint(x: 20, y: top), size: size)
      top += size.height
    }
  }
}
