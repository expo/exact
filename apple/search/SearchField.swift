import UIKit

class LineSearchField: UISearchTextField, FittedField {
  var line = FieldLine()

  override var intrinsicContentSize: CGSize { line.intrinsic(super.intrinsicContentSize) }

  override var font: UIFont? {
    willSet { if font != newValue { resetLine() } }
  }

  override func layoutSubviews() {
    fitLine()
    super.layoutSubviews()
  }

  override func textRect(forBounds bounds: CGRect) -> CGRect {
    super.textRect(forBounds: line.textBounds(bounds))
  }

  override func editingRect(forBounds bounds: CGRect) -> CGRect {
    super.editingRect(forBounds: line.editingBounds(bounds))
  }

  override func placeholderRect(forBounds bounds: CGRect) -> CGRect {
    line.placeholder(super.placeholderRect(forBounds: bounds))
  }
}

@MainActor func singleLineFieldType(_ view: SessionView, _ node: ExactSceneNode) -> UIView.Type {
  let id = node.node
  let hints: ExactSceneFieldHints? = view.snapshot?.row(id, .fieldhints)
  if let held = view.views[id] as? UITextField,
    nativeSearchField(held) || held.markedTextRange != nil
  {
    return type(of: listSearchContainer(view, held))
  }
  if let hints, let type = listSearchType(view, hints) {
    return type
  }
  if node.flags & SceneFlag.fieldBare == 0,
    let r = hints, r.search != 0
  {
    return inlineSearchType(view, r) ?? SessionView.PlatformSearchField.self
  }
  return SessionView.PlatformTextField.self
}

private func listSearchType(_: some UIView, _: ExactSceneFieldHints) -> UIView.Type? { nil }
private func inlineSearchType(_: some UIView, _: ExactSceneFieldHints) -> UIView.Type? { nil }

@inline(__always) func tracksFieldSwaps(_: SessionView) -> Bool { true }

// A hint can replace an editor without changing its frame or generation.
@MainActor func finishFieldSwap(
  _ view: SessionView, _ previous: UIView?, _ id: UInt32,
  _ gates: inout Set<UInt32>, _ geometry: inout [UInt32], _ replaced: inout [UInt32]
) {
  guard let old = previous as? UITextField, let field = view.views[id] as? UITextField else {
    return
  }
  gates.insert(id)
  geometry.append(id)
  replaced.append(id)
  if !old.isSecureTextEntry, let node = view.snapshot?.node(id),
    !view.textInputReadsValue(node.flags)
  {
    field.text = old.text
  }
}

private func listSearchContainer(_: some UIView, _ view: UIView) -> UIView { view }

@MainActor func searchActionWidth(_ bar: UIToolbar, within width: CGFloat) -> CGFloat {
  if let title = bar.items?.first?.title {
    let font = UIFont.preferredFont(forTextStyle: .body)
    let measured = (title as NSString).size(withAttributes: [.font: font]).width
    return min(width, max(56, ceil(measured) + 32))
  }
  if #available(iOS 26, *) { return min(width, 56) }
  return labelledSearchActionWidth(bar, within: width)
}

@MainActor func labelledSearchActionWidth(_ bar: UIToolbar, within width: CGFloat) -> CGFloat {
  bar.layoutIfNeeded()
  // Earlier system items can expose their localized title only in the rendered label.
  func labelWidth(_ view: UIView) -> CGFloat {
    if let label = view as? UILabel { return label.intrinsicContentSize.width }
    return view.subviews.reduce(0) { max($0, labelWidth($1)) }
  }
  return min(width, max(56, ceil(labelWidth(bar)) + 32))
}

extension SessionView {
  func discardSearchDraft(_ field: UITextField, _ id: UInt32) {
    composingFields[id] = nil
    dirtyFields[id] = nil
    clearUnpostedFieldCapture(field)
    fieldCompletion(field, .cancel)
    clearTextInputChange(id)
    forgetFieldLength(field)
  }
}
