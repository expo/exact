import AppKit

final class ReadingTextView: NSTextView {
  weak var sentence: Sentence?

  override func mouseDown(with event: NSEvent) {
    let point = convert(event.locationInWindow, from: nil)
    super.mouseDown(with: event)
    guard event.clickCount == 1, selectedRange().length == 0,
      event.modifierFlags.intersection([.shift, .command, .option, .control]).isEmpty
    else { return }
    sentence?.activate(at: point)
  }
}

final class ReadingView: NSView {
  let text = ReadingTextView(usingTextLayoutManager: true)
  private weak var sentence: Sentence?
  override var isFlipped: Bool { true }
  var storage: NSTextStorage { text.textStorage! }
  var bodyFont: NSFont { .preferredFont(forTextStyle: .body) }
  var ink: NSColor { .labelColor }
  var origin: CGPoint { text.textContainerOrigin }

  func prepare(_ sentence: Sentence) {
    self.sentence = sentence
    text.drawsBackground = false
    text.isEditable = false
    text.isSelectable = true
    text.isRichText = false
    text.isVerticallyResizable = false
    let container = text.textContainer!
    container.lineFragmentPadding = 0
    container.widthTracksTextView = true
    container.heightTracksTextView = false
    container.size.height = .greatestFiniteMagnitude
    addSubview(text)
    text.sentence = sentence
  }

  var measuredHeight: CGFloat {
    let manager = text.textLayoutManager!
    manager.ensureLayout(for: manager.documentRange)
    return manager.usageBoundsForTextContainer.maxY + origin.y
  }

  func inset(_ room: CGFloat) {
    text.textContainerInset = CGSize(width: 0, height: room)
  }

  func describe(_ hint: String?) { text.setAccessibilityHelp(hint) }

  func refresh() {
    needsLayout = true
    needsDisplay = true
  }

  override func viewDidChangeEffectiveAppearance() {
    super.viewDidChangeEffectiveAppearance()
    refresh()
  }

  override func layout() {
    super.layout()
    text.frame = bounds
    sentence?.layout()
  }

  override func draw(_ rect: CGRect) {
    if let context = NSGraphicsContext.current?.cgContext {
      sentence?.draw(context, accent: .controlAccentColor)
    }
  }
}
