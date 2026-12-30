import UIKit

@MainActor func inlineSearchType(_: SessionView, _ hints: ExactSceneFieldHints) -> UIView.Type? {
  hints.editor_events & 256 != 0 ? InlineSearch.self : nil
}

@MainActor func inlineSearchActions(_: SessionView, _ element: Any) -> [Any]? {
  guard let field = element as? InlineSearch, !field.accessibilityElementsHidden,
    let bar = field.cancelBar
  else { return nil }
  return [field, bar]
}

@MainActor func inlineSearchList(_ host: SessionView, _ elements: [Any]) -> [Any] {
  elements.flatMap { inlineSearchActions(host, $0) ?? [$0] }
}

@MainActor func recycleSearch(_: SessionView, _ input: TextInputView) {
  if let field = input as? InlineSearch, field.isFirstResponder { field.resignFirstResponder() }
}

// The field remains the scene view. UIKit supplies the localized action and
// chooses its presentation, including the glass close button on iOS 26.
final class InlineSearch: SessionView.PlatformSearchField {
  private(set) var cancelBar: UIToolbar?
  private var measuring = false
  private var cancelled = false

  override func becomeFirstResponder() -> Bool {
    guard super.becomeFirstResponder() else { return false }
    if cancelBar == nil && isFirstResponder {
      cancelled = false
      let bar = UIToolbar()
      let appearance = UIToolbarAppearance()
      appearance.configureWithTransparentBackground()
      bar.standardAppearance = appearance
      bar.compactAppearance = appearance
      bar.items = [
        UIBarButtonItem(barButtonSystemItem: .cancel, target: self, action: #selector(cancel))
      ]
      cancelBar = bar
      addSubview(bar)
      setNeedsLayout()
    }
    return true
  }

  @discardableResult override func resignFirstResponder() -> Bool {
    guard super.resignFirstResponder() else { return false }
    cancelBar?.removeFromSuperview()
    cancelBar = nil
    setNeedsLayout()
    return true
  }

  override var isEnabled: Bool {
    didSet { if !isEnabled && isFirstResponder { resignFirstResponder() } }
  }

  override var isHidden: Bool {
    didSet { if isHidden && isFirstResponder { resignFirstResponder() } }
  }

  override var isUserInteractionEnabled: Bool {
    didSet { if !isUserInteractionEnabled && isFirstResponder { resignFirstResponder() } }
  }

  override func removeFromSuperview() {
    if isFirstResponder { resignFirstResponder() }
    if let host = textInputHost, host.views[UInt32(clamping: tag)] !== self { delegate = nil }
    super.removeFromSuperview()
  }

  private var actionWidth: CGFloat {
    guard cancelBar != nil else { return 0 }
    if #available(iOS 26, *) { return min(bounds.width, 56) }
    return min(bounds.width, 116)
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard let bar = cancelBar else { return }
    let edge: CGRectEdge =
      effectiveUserInterfaceLayoutDirection == .rightToLeft ? .minXEdge : .maxXEdge
    bar.frame = bounds.divided(atDistance: actionWidth, from: edge).slice
    bringSubviewToFront(bar)
  }

  private func editorRect(_ bounds: CGRect, _ body: (CGRect) -> CGRect) -> CGRect {
    guard !measuring, cancelBar != nil else { return body(bounds) }
    measuring = true
    defer { measuring = false }
    var box = bounds
    box.size.width = max(0, bounds.width - actionWidth)
    let rect = body(box)
    return effectiveUserInterfaceLayoutDirection == .rightToLeft
      ? rect.offsetBy(dx: actionWidth, dy: 0) : rect
  }

  override func borderRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.borderRect(forBounds: $0) }
  }

  override func textRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.textRect(forBounds: $0) }
  }

  override func editingRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.editingRect(forBounds: $0) }
  }

  override func placeholderRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.placeholderRect(forBounds: $0) }
  }

  override func leftViewRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.leftViewRect(forBounds: $0) }
  }

  override func rightViewRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.rightViewRect(forBounds: $0) }
  }

  override func clearButtonRect(forBounds bounds: CGRect) -> CGRect {
    editorRect(bounds) { super.clearButtonRect(forBounds: $0) }
  }

  @objc private func cancel(_ sender: UIBarButtonItem) {
    let id = UInt32(clamping: tag)
    guard sender === cancelBar?.items?.first, !cancelled, let host = textInputHost,
      host.textInputPermitsEdit(self), let target = host.snapshot?.nativeTarget(id)
    else { return }
    cancelled = true
    host.forgetMarkedRange(self)
    host.composingFields[id] = nil
    host.dirtyFields[id] = nil
    host.clearUnpostedFieldCapture(self)
    host.fieldCompletion(self, .cancel)
    host.clearTextInputChange(id)
    host.forgetFieldLength(self)
    if let value = host.fieldValues[id] {
      text = value
    } else if let mark = markedTextRange {
      replace(mark, withText: "")
    }
    unmarkText()
    host.nativeInput(target, .requestclose, request: 0, value: "")
    resignFirstResponder()
  }

  // UIKit can send one more edit after resignation. Ignore it until the next focus.
  override func sendAction(_ action: Selector, to target: Any?, for event: UIEvent?) {
    if cancelled && action == #selector(SessionView.edit(_:)) { return }
    super.sendAction(action, to: target, for: event)
  }
}
