import UIKit

private func insetContentBounds(_ bounds: CGRect, _ insets: UIEdgeInsets) -> CGRect {
  CGRect(
    x: bounds.minX + insets.left, y: bounds.minY + insets.top,
    width: max(0, bounds.width - insets.left - insets.right),
    height: max(0, bounds.height - insets.top - insets.bottom))
}

final class InsetTextField: UITextField {
  var contentInsets = UIEdgeInsets.zero {
    didSet {
      if contentInsets != oldValue {
        setNeedsLayout()
        setNeedsDisplay()
      }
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

final class InsetSearchTextField: UISearchTextField {
  var contentInsets = UIEdgeInsets.zero {
    didSet {
      if contentInsets != oldValue {
        setNeedsLayout()
        setNeedsDisplay()
      }
    }
  }
  private var insetting = false

  private func withContentBounds(_ bounds: CGRect, _ body: (CGRect) -> CGRect) -> CGRect {
    guard !insetting, contentInsets != .zero else { return body(bounds) }
    let inset = insetContentBounds(bounds, contentInsets)
    insetting = true
    defer { insetting = false }
    return body(CGRect(origin: .zero, size: inset.size)).offsetBy(
      dx: inset.origin.x, dy: inset.origin.y)
  }

  override func textRect(forBounds bounds: CGRect) -> CGRect {
    withContentBounds(bounds) { super.textRect(forBounds: $0) }
  }

  override func editingRect(forBounds bounds: CGRect) -> CGRect {
    withContentBounds(bounds) { super.editingRect(forBounds: $0) }
  }

  override func placeholderRect(forBounds bounds: CGRect) -> CGRect {
    withContentBounds(bounds) { super.placeholderRect(forBounds: $0) }
  }

  override func leftViewRect(forBounds bounds: CGRect) -> CGRect {
    withContentBounds(bounds) { super.leftViewRect(forBounds: $0) }
  }

  override func rightViewRect(forBounds bounds: CGRect) -> CGRect {
    withContentBounds(bounds) { super.rightViewRect(forBounds: $0) }
  }

  override func clearButtonRect(forBounds bounds: CGRect) -> CGRect {
    withContentBounds(bounds) { super.clearButtonRect(forBounds: $0) }
  }
}

extension SessionView {
  typealias PlatformTextField = InsetTextField
  typealias PlatformSearchField = InsetSearchTextField

  func applyFieldInsets(_ field: UITextField, _ id: UInt32) {
    let insets = fieldContentInsets(id)
    if let inset = field as? InsetTextField {
      inset.contentInsets = insets
    } else if let inset = field as? InsetSearchTextField {
      inset.contentInsets = insets
    }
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
