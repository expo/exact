import AppKit

private final class ReadingScrollView: NSScrollView {
  override func scrollWheel(with event: NSEvent) {
    if hasVerticalScroller {
      super.scrollWheel(with: event)
    } else {
      nextResponder?.scrollWheel(with: event)
    }
  }
}

final class ReadingView: NSTextView, NSTextViewDelegate, NSTextStorageDelegate {
  weak var owner: Editor?
  private(set) var base: [NSAttributedString.Key: Any] = [:]
  private var converting = false
  private var next = false
  private var reported = CGSize.zero
  override var undoManager: UndoManager? { owner?.history }
  var storage: NSTextStorage { textStorage! }
  var selection: NSRange {
    get { selectedRange() }
    set { setSelectedRange(newValue) }
  }
  var isConverting: Bool { converting || hasMarkedText() }

  func selects(_ range: NSRange) -> Bool {
    window?.firstResponder === self && selectedRanges == [NSValue(range: range)]
  }

  func textViewDidChangeSelection(_ notification: Notification) {
    owner?.selectionVersion &+= 1
  }

  override func menu(for event: NSEvent) -> NSMenu? {
    let menu = super.menu(for: event)
    guard let menu, let owner, let choose = owner.readingAction(selection) else { return menu }
    menu.addItem(.separator())
    let item = menu.addItem(
      withTitle: owner.editReadingTitle, action: #selector(editReading(_:)), keyEquivalent: "")
    item.target = self
    item.representedObject = choose
    return menu
  }

  @objc private func editReading(_ item: NSMenuItem) {
    (item.representedObject as? () -> Void)?()
  }

  @objc func undo(_ sender: Any?) { undoManager?.undo() }
  @objc func redo(_ sender: Any?) { undoManager?.redo() }

  override func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
    if item.action == #selector(editReading(_:)) { return true }
    if item.action == #selector(undo(_:)) { return undoManager?.canUndo == true }
    if item.action == #selector(redo(_:)) { return undoManager?.canRedo == true }
    return super.validateUserInterfaceItem(item)
  }

  static func make() -> ReadingView { ReadingView(usingTextLayoutManager: true) }

  func containerView() -> NSView {
    let scroll = ReadingScrollView()
    scroll.drawsBackground = false
    scroll.hasVerticalScroller = !next
    scroll.autohidesScrollers = true
    scroll.documentView = self
    return scroll
  }

  func prepare(_ editor: Editor) {
    owner = editor
    delegate = self
    storage.delegate = self
    isRichText = false
    drawsBackground = false
    isVerticallyResizable = true
    autoresizingMask = [.width]
    textContainer!.widthTracksTextView = true
    textContainer!.size.height = .greatestFiniteMagnitude
  }

  func detach() {
    delegate = nil
    if window?.firstResponder === self { window?.makeFirstResponder(nil) }
  }

  func updateStyle(replacingText text: String) {
    let font = NSFont.preferredFont(forTextStyle: .body)
    let style = NSMutableParagraphStyle()
    style.lineSpacing = ceil(font.pointSize / 2)
    self.font = font
    textColor = .labelColor
    defaultParagraphStyle = style
    textContainerInset = CGSize(width: 0, height: 8 + style.lineSpacing)
    base = [.font: font, .paragraphStyle: style, .foregroundColor: NSColor.labelColor]
    storage.setAttributedString(NSAttributedString(string: text, attributes: base))
    typingAttributes = base
  }

  func setReturnKey(_ key: ReadingReturnKey) {
    guard next != (key == .next) else { return }
    next = key == .next
    enclosingScrollView?.hasVerticalScroller = !next
    if next {
      enclosingScrollView?.contentView.scroll(to: .zero)
    } else if reported != .zero {
      reported = .zero
      owner?.events.intrinsicSize(.zero)
    }
    invalidateFit()
  }

  func invalidateFit() {
    if next { needsLayout = true }
  }

  override func layout() {
    super.layout()
    guard next, bounds.width > 0, let manager = textLayoutManager else { return }
    manager.ensureLayout(for: manager.documentRange)
    let height = max(manager.usageBoundsForTextContainer.maxY, font?.pointSize ?? 0)
    let size = CGSize(width: bounds.width, height: ceil(height + 2 * textContainerInset.height))
    guard size != reported else { return }
    reported = size
    owner?.events.intrinsicSize(size)
  }

  override func insertNewline(_ sender: Any?) {
    guard next else { return super.insertNewline(sender) }
    if hasMarkedText() { return unmarkText() }
    if selection.length > 0 { return deleteBackward(sender) }
    if let document = owner?.commit() { try? owner?.emitSubmitted(document) }
  }

  private func singleLineReplacement(_ text: String?) -> String? {
    guard next, let text, text.contains(where: \.isNewline) else { return nil }
    return text.filter { !$0.isNewline }
  }

  override func shouldChangeText(in range: NSRange, replacementString text: String?) -> Bool {
    if !converting, let value = singleLineReplacement(text) {
      if !value.isEmpty || range.length > 0 { insertText(value, replacementRange: range) }
      return false
    }
    return super.shouldChangeText(in: range, replacementString: text)
  }

  nonisolated func textStorage(
    _ storage: NSTextStorage, willProcessEditing mask: NSTextStorageEditActions,
    range: NSRange, changeInLength delta: Int
  ) {
    guard mask.contains(.editedCharacters) else { return }
    let suffix = storage.length - NSMaxRange(range)
    MainActor.assumeIsolated { owner?.edited(prefix: range.location, suffix: suffix) }
  }

  override func didChangeText() {
    super.didChangeText()
    owner?.commit()
  }

  // AppKit sends didChangeText before installing the mark and can remove
  // and reinsert the candidate when ending it. Wait for the outer call.
  private func convert(_ body: () -> Void) {
    let nested = converting
    converting = true
    body()
    converting = nested
    if !nested { owner?.commit() }
  }

  override func setMarkedText(_ text: Any, selectedRange: NSRange, replacementRange: NSRange) {
    convert {
      super.setMarkedText(text, selectedRange: selectedRange, replacementRange: replacementRange)
    }
  }

  override func insertText(_ text: Any, replacementRange: NSRange) {
    guard isConverting else { return super.insertText(text, replacementRange: replacementRange) }
    let value = (text as? NSAttributedString)?.string ?? text as? String
    if next, hasMarkedText(), value == "\n" || value == "\r" { return unmarkText() }
    let replacement: Any = singleLineReplacement(value) ?? text
    convert { super.insertText(replacement, replacementRange: replacementRange) }
  }

  override func unmarkText() {
    convert {
      if next, hasMarkedText(),
        let value = singleLineReplacement((string as NSString).substring(with: markedRange()))
      {
        super.insertText(value, replacementRange: markedRange())
      } else {
        super.unmarkText()
      }
    }
  }

  func clearMark() {
    guard hasMarkedText() else { return }
    inputContext?.discardMarkedText()
    super.unmarkText()
  }
}
