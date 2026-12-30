import UIKit

@MainActor func textAreaEdited(_ area: SceneTextArea) {
  (area as? DecoratedTextArea)?.edited()
}

/// TextKit discards rendering attributes as it lays out edited fragments.
/// Only changes to the letters belong in the backing storage.
class DecoratedTextArea: DecoratedTextAreaBase {
  private var spans: [ExactSceneFieldSpan] = []
  private var installed = false
  var composition: CFRunLoopObserver? { FieldPaintCompletion.observer(self) }
  private var appliedWire = ""
  private var textChanged = false

  // UITextView reports the first character's font after a storage edit.
  private var fieldFont: UIFont?
  private var hasFonts = false
  override var font: UIFont? {
    get { hasFonts ? fieldFont : super.font }
    set {
      fieldFont = newValue
      super.font = newValue
      textChanged = true
    }
  }

  private func updateFonts() {
    let needed = spans.contains { $0.flags >= 256 }
    guard needed || hasFonts, let base = fieldFont ?? super.font else { return }
    fieldFont = base
    hasFonts = needed
    applyFieldFonts(textStorage, base, spans) { weight, slant in
      guard let host = self.textInputHost, let id = UInt32(exactly: self.tag) else { return nil }
      return decoratedFieldFont(host, id, base.pointSize, weight, slant)
    }
    if typingAttributes[.font] as? UIFont != base { typingAttributes[.font] = base }
  }

  override func insertText(_ text: String) {
    if hasFonts, markedTextRange == nil, let fieldFont {
      typingAttributes[.font] = fieldFont
    }
    super.insertText(text)
  }

  fileprivate func edited() {
    textChanged = true
    if !spans.isEmpty && markedTextRange != nil { applyDecorations() }
  }

  override var text: String! {
    didSet {
      textChanged = true
      applyDecorations()
    }
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    if !spans.isEmpty && markedTextRange != nil { applyDecorations() }
  }

  override func textInputResetRecycled() {
    if let layout = textLayoutManager { clearDecorations(layout) }
    updateFonts()
    fieldFont = nil
    super.textInputResetRecycled()
  }

  private func clearDecorations(_ layout: NSTextLayoutManager) {
    guard !spans.isEmpty else { return }
    appliedWire = ""
    spans = []
    // TextKit moves rendering attributes with edits, even in untouched paragraphs.
    layout.invalidateRenderingAttributes(for: layout.documentRange)
  }

  func applyDecorations() {
    guard composition == nil, let layout = textLayoutManager,
      let host = textInputHost, let scene = host.snapshot, let id = UInt32(exactly: tag),
      host.views[id] === self
    else { return }
    let wire = stringBytes {
      exact_snapshot_side_text(scene.raw, SceneTable.fielddecorations.rawValue, UInt64(id), $0)
    }
    if markedTextRange != nil {
      guard !spans.isEmpty || !wire.isEmpty else { return }
      clearDecorations(layout)
      FieldPaintCompletion.watch(
        self, marked: { $0.markedTextRange != nil }, repaint: { $0.applyDecorations() })
      return
    }
    defer { textChanged = false }
    if wire == appliedWire {
      guard textChanged || (hasFonts && spans.isEmpty) else { return }
      updateFonts()
      guard !spans.isEmpty else { return }
      layout.invalidateRenderingAttributes(for: layout.documentRange)
      paint(layout, in: nil)
      return
    }
    guard let decoded = fieldSpans(wire) else {
      host.refuse("Invalid field decoration spans")
      return
    }
    clearDecorations(layout)
    appliedWire = wire
    spans = decoded
    updateFonts()
    if !installed {
      installed = true
      let validate = layout.renderingAttributesValidator
      layout.renderingAttributesValidator = { [weak self] manager, fragment in
        validate?(manager, fragment)
        self?.paint(manager, in: fragment.rangeInElement)
      }
    }
    paint(layout, in: nil)
  }

  private func paint(_ layout: NSTextLayoutManager, in fragment: NSTextRange?) {
    guard markedTextRange == nil else { return }
    layout.paintField(spans, textStorage.length, fragment, controlColour)
  }
}
