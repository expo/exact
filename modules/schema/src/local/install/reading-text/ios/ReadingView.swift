import UIKit

final class ReadingView: UIView, UIGestureRecognizerDelegate {
  let text = UITextView(usingTextLayoutManager: true)
  private weak var sentence: Sentence?
  var storage: NSTextStorage { text.textStorage }
  var bodyFont: UIFont { .preferredFont(forTextStyle: .body, compatibleWith: traitCollection) }
  var ink: UIColor { .label }
  var origin: CGPoint { CGPoint(x: 0, y: text.textContainerInset.top) }

  // The assigned height can still be one point or belong to a smaller text size.
  var measuredHeight: CGFloat {
    text.sizeThatFits(CGSize(width: bounds.width, height: .greatestFiniteMagnitude)).height
  }

  func prepare(_ sentence: Sentence) {
    self.sentence = sentence
    isOpaque = false
    contentMode = .redraw
    text.isEditable = false
    text.isSelectable = true
    text.isScrollEnabled = false
    text.backgroundColor = .clear
    text.textContainer.lineFragmentPadding = 0
    text.contentInsetAdjustmentBehavior = .never
    addSubview(text)
    let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
    tap.delegate = self
    tap.cancelsTouchesInView = false
    text.addGestureRecognizer(tap)
  }

  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer,
    shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool { other is UITapGestureRecognizer }

  @objc private func tapped(_ tap: UITapGestureRecognizer) {
    sentence?.activate(at: tap.location(in: self))
  }

  func inset(_ room: CGFloat) {
    text.textContainerInset = UIEdgeInsets(top: room, left: 0, bottom: 0, right: 0)
  }

  func describe(_ hint: String?) { text.accessibilityHint = hint }

  func refresh() {
    setNeedsLayout()
    setNeedsDisplay()
  }

  override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
    super.traitCollectionDidChange(previousTraitCollection)
    refresh()
  }

  override func tintColorDidChange() {
    super.tintColorDidChange()
    setNeedsDisplay()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    text.frame = bounds
    sentence?.layout()
  }

  override func draw(_ rect: CGRect) {
    if let context = UIGraphicsGetCurrentContext() {
      sentence?.draw(context, accent: tintColor)
    }
  }
}
