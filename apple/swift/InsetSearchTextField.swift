import UIKit

final class InsetSearchTextField: UISearchTextField {
  var contentInsets = UIEdgeInsets.zero {
    didSet {
      guard contentInsets != oldValue else { return }
      setNeedsLayout()
      setNeedsDisplay()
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
  typealias PlatformSearchField = InsetSearchTextField

  func applySearchInsets(_ field: UITextField, _ id: UInt32) {
    (field as? InsetSearchTextField)?.contentInsets = fieldContentInsets(id)
  }
}
