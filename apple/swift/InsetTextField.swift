import UIKit

func insetContentBounds(_ bounds: CGRect, _ insets: UIEdgeInsets) -> CGRect {
  CGRect(
    x: bounds.minX + insets.left, y: bounds.minY + insets.top,
    width: max(0, bounds.width - insets.left - insets.right),
    height: max(0, bounds.height - insets.top - insets.bottom))
}

final class InsetTextField: UITextField {
  var contentInsets = UIEdgeInsets.zero {
    didSet {
      guard contentInsets != oldValue else { return }
      setNeedsLayout()
      setNeedsDisplay()
    }
  }

  // UIKit positions its placeholder through textRect(forBounds:).
  override func textRect(forBounds bounds: CGRect) -> CGRect {
    super.textRect(forBounds: insetContentBounds(bounds, contentInsets))
  }

  override func editingRect(forBounds bounds: CGRect) -> CGRect {
    super.editingRect(forBounds: insetContentBounds(bounds, contentInsets))
  }
}

extension SessionView {
  typealias PlatformTextField = InsetTextField

  @inline(__always) private func applySearchInsets<T>(_ field: T, _ id: UInt32) {}

  func applyFieldInsets(_ field: UITextField, _ id: UInt32) {
    (field as? InsetTextField)?.contentInsets = fieldContentInsets(id)
    applySearchInsets(field, id)
  }

  func fieldContentInsets(_ id: UInt32) -> UIEdgeInsets {
    let edges: ExactSceneFieldInsets? = snapshot?.row(id, .fieldinsets)
    return edges.map {
      UIEdgeInsets(
        top: CGFloat($0.top), left: CGFloat($0.left),
        bottom: CGFloat($0.bottom), right: CGFloat($0.right))
    } ?? .zero
  }
}
