import AppKit

@MainActor func laySymbols(_ view: SceneTextView) {
  // Only the outer paragraph has lines. The view of an element inside it has no size.
  guard let label = view.label, label.runs.joined != nil, !(view.superview is SceneTextView)
  else { return }
  laySymbols(view, view.readerText(label)) { key, id, _ in
    view.inlineHits.layout(view, key).compactMap { $0.1 == id ? $0.0 : nil }
  }
}

extension SceneTextView {
  // The host sets the frame of a new view before the view has a paragraph.
  override func didAddSubview(_ view: NSView) {
    super.didAddSubview(view)
    symbolAdded(to: self)
  }
}
