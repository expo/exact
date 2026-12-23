import UIKit

/// TextKit discards rendering attributes as it lays out edited fragments.
/// Restore paint there without editing the backing string or typing attributes.
class DecoratedTextArea: DecoratedTextAreaBase {
  private var spans: [ExactSceneFieldSpan] = []
  private var installed = false

  override var text: String! {
    didSet { applyDecorations() }
  }

  override func unmarkText() {
    super.unmarkText()
    applyDecorations()
  }

  override func textInputResetRecycled() {
    if let layout = textLayoutManager { clearDecorations(layout) }
    super.textInputResetRecycled()
  }

  private func clearDecorations(_ layout: NSTextLayoutManager) {
    let previous = spans
    spans = []
    for span in previous {
      if let range = range(span, layout) {
        layout.invalidateRenderingAttributes(for: range)
      }
    }
  }

  func applyDecorations() {
    guard markedTextRange == nil, let layout = textLayoutManager,
      let host = textInputHost, let scene = host.snapshot, let id = UInt32(exactly: tag),
      host.views[id] === self
    else { return }
    let wire = stringBytes {
      exact_snapshot_side_text(scene.raw, SceneTable.fielddecorations.rawValue, UInt64(id), $0)
    }
    guard !wire.isEmpty || !spans.isEmpty else { return }
    let width = MemoryLayout<ExactSceneFieldSpan>.stride
    guard let data = Data(base64Encoded: wire), data.count.isMultiple(of: width) else {
      host.refuse("Invalid field decoration spans")
      return
    }
    clearDecorations(layout)
    spans = data.withUnsafeBytes { bytes in
      stride(from: 0, to: bytes.count, by: width).map {
        bytes.loadUnaligned(fromByteOffset: $0, as: ExactSceneFieldSpan.self)
      }
    }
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

  private func range(_ span: ExactSceneFieldSpan, _ layout: NSTextLayoutManager) -> NSTextRange? {
    let end = min(Int(span.end), textStorage.length)
    guard Int(span.start) < end, let content = layout.textContentManager,
      let a = content.location(content.documentRange.location, offsetBy: Int(span.start)),
      let b = content.location(content.documentRange.location, offsetBy: end)
    else { return nil }
    return NSTextRange(location: a, end: b)
  }

  private func paint(_ layout: NSTextLayoutManager, in fragment: NSTextRange?) {
    guard markedTextRange == nil else { return }
    for span in spans {
      guard var range = range(span, layout) else { continue }
      if let fragment {
        guard let part = range.intersection(fragment) else { continue }
        range = part
      }
      if span.flags & 1 != 0 {
        layout.addRenderingAttribute(
          .foregroundColor, value: controlColour(span.light, span.dark), for: range)
      }
      if span.flags & 2 != 0 {
        let background = controlColour(span.background_light, span.background_dark)
        layout.addRenderingAttribute(.backgroundColor, value: background, for: range)
      }
      if span.flags & 8 != 0 {
        layout.addRenderingAttribute(
          .underlineStyle, value: NSUnderlineStyle.single.rawValue, for: range)
      }
      if span.flags & 16 != 0 {
        layout.addRenderingAttribute(
          .strikethroughStyle, value: NSUnderlineStyle.single.rawValue, for: range)
      }
    }
  }
}
