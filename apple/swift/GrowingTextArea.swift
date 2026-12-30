import UIKit

@inline(__always) private func resizeEditorLines<T>(_: @autoclosure () -> T) {}
@inline(__always) private func needsDismissalPan(_: some UITextView) -> Bool { false }

class GrowingTextArea: SceneTextArea {
  #if TYPOGRAPHY
    private struct Line: Equatable {
      let font: UIFont
      let height: CGFloat?
      let spacing: CGFloat
      let alignment: NSTextAlignment
    }
    private var line: Line?

    override func textInputApplyStyle(
      font: UIFont, adjustsFont: Bool, color: UIColor, alignment: NSTextAlignment?
    ) {
      super.textInputApplyStyle(
        font: font, adjustsFont: adjustsFont, color: color, alignment: alignment)
      guard markedTextRange == nil else { return }
      let id = UInt32(clamping: tag)
      let scene = textInputHost?.snapshot
      let hints: ExactSceneFieldHints? = scene?.row(id, .fieldhints)
      let row: ExactSceneTextStyle? = scene?.row(id, .textstyle)
      let next = row.flatMap { r -> Line? in
        let authored = hints?.content_sizing == 1 ? CGFloat(r.line_height) : nil
        let height = r.line_height_set == 0 ? normalLineHeight(font) : authored
        guard height != nil || r.spacing != 0 else { return nil }
        return Line(
          font: font, height: height, spacing: CGFloat(r.spacing), alignment: textAlignment)
      }
      let normal = row.map { $0.line_height_set == 0 || fixedLine(CGFloat($0.line_height)) == nil }
      editorFallback(
        textLayoutManager,
        hints?.content_sizing == 1 && hints?.markdown == 0 && normal == true
          && normalLineHeight(font) != nil)
      if line != next {
        line = next
        applyEditorLineMetrics(self, font, next?.height, next?.spacing ?? 0)
        let value = placeholderLabel.text ?? ""
        if next == nil { placeholderLabel.attributedText = nil }
        textInputSetPlaceholder(value, colour: placeholderLabel.textColor)
      }
    }

    override var text: String! {
      didSet {
        if let line, let font, markedTextRange == nil {
          applyEditorLineMetrics(self, font, line.height, line.spacing)
        }
      }
    }

    override func textInputSetPlaceholder(_ value: String, colour: UIColor?) {
      super.textInputSetPlaceholder(value, colour: colour)
      guard let line else { return }
      placeholderLabel.attributedText = NSAttributedString(
        string: value,
        attributes: editorLineAttributes(line.font, line.height, line.alignment, line.spacing))
    }
  #endif

  private var laidOutHeight: CGFloat?
  private var viewport = (top: CGFloat.zero, bottom: CGFloat.zero)
  private var revealCaret = false

  override func textDidChange() {
    super.textDidChange()
    if isFirstResponder {
      revealCaret = true
      setNeedsLayout()
    }
  }

  override func adjustedContentInsetDidChange() {
    super.adjustedContentInsetDidChange()
    setNeedsLayout()
  }

  override func textInputResetRecycled() {
    super.textInputResetRecycled()
    laidOutHeight = nil
    revealCaret = false
  }

  private var textHeight: CGFloat {
    sizeThatFits(CGSize(width: bounds.width, height: .greatestFiniteMagnitude)).height
  }

  fileprivate var changesLines: Bool {
    guard let laidOutHeight, window != nil, markedTextRange == nil else { return false }
    let pixel = 1 / max(1, traitCollection.displayScale)
    let height = textHeight
    // Once the editor overflows, only a return below its box can shrink it.
    if laidOutHeight > bounds.height + pixel { return height < bounds.height - pixel }
    return abs(height - laidOutHeight) > pixel
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    resizeEditorLines(textLayoutManager)
    let hints: ExactSceneFieldHints? = textInputHost?.snapshot?.row(
      UInt32(clamping: tag), .fieldhints)
    // A non-scrolling UITextView can retain its old contentSize after an assignment.
    let firstLayout = laidOutHeight == nil
    laidOutHeight = hints?.content_sizing == 1 ? textHeight : nil
    let edited = revealCaret
    revealCaret = false
    guard let height = laidOutHeight else {
      if !isScrollEnabled { isScrollEnabled = true }
      return
    }
    let pixel = 1 / max(1, traitCollection.displayScale)
    let room = bounds.height - adjustedContentInset.top - adjustedContentInset.bottom
    let scroll = height - room > pixel || needsDismissalPan(self)
    if isScrollEnabled != scroll { isScrollEnabled = scroll }

    // Enabling scrolling can change UIKit's automatic insets.
    let top = adjustedContentInset.top
    let bottom = bounds.height - adjustedContentInset.bottom
    let resized = viewport != (top, bottom)
    viewport = (top, bottom)
    if !scroll {
      let origin = CGPoint(x: 0, y: -top)
      if contentOffset != origin { contentOffset = origin }
      return
    }
    // UIKit can try to reveal a new line before scrolling is enabled.
    // Leave a reader's position alone between edits.
    guard firstLayout || resized || edited else { return }
    var y = contentOffset.y
    if edited, let end = selectedTextRange?.end {
      let caret = caretRect(for: end)
      if caret.minY.isFinite && caret.maxY.isFinite {
        var pad = textContainerInset
        if caret.height + pad.top + pad.bottom > bottom - top { pad = .zero }
        y = min(max(y, caret.maxY + pad.bottom - bottom), caret.minY - pad.top - top)
      }
    }
    y = max(-top, min(y, height - bottom))
    if contentOffset.y != y { contentOffset.y = y }
  }
}

extension SessionView {
  func runFieldEdit(_ id: UInt32) {
    // UIKit can commit the new line before a queued turn resizes its box.
    guard postedRuns == 0, acknowledgement == nil, !publication.unapplied, !applyingRevision,
      composingFields[id] == nil, let area = views[id] as? GrowingTextArea, area.changesLines
    else { return runPosted(shown: true) }
    guard UIView.areAnimationsEnabled, !UIAccessibility.isReduceMotionEnabled else {
      return runPosted(shown: true, immediately: true)
    }
    UIViewPropertyAnimator(
      duration: 0.25, controlPoint1: CGPoint(x: 0.2, y: 0.9), controlPoint2: CGPoint(x: 0.3, y: 1)
    ) {
      self.joining(true) { self.runPosted(shown: true, immediately: true) }
    }.startAnimation()
  }
}
