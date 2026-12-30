import UIKit

final class ReadingView: UITextView, UITextViewDelegate, NSTextStorageDelegate, UITextPasteDelegate
{
  static func make() -> ReadingView { ReadingView() }
  func containerView() -> UIView { self }
  var storage: NSTextStorage { textStorage }
  var selection: NSRange {
    get { selectedRange }
    set { selectedRange = newValue }
  }
  var isConverting: Bool { markedTextRange != nil }
  func clearMark() {
    if isConverting { super.unmarkText() }
  }

  func detach() {
    pasteDelegate = nil
    delegate = nil
    resignFirstResponder()
  }

  weak var owner: Editor?
  private var returnKey: ReadingReturnKey = .newline
  private var reported = CGSize.zero
  private var needsFit = false
  private(set) var base: [NSAttributedString.Key: Any] = [:]
  override var undoManager: UndoManager? { owner?.history }

  func prepare(_ editor: Editor) {
    owner = editor
    delegate = self
    textStorage.delegate = self
    if #available(iOS 17, *) {
      registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) {
        (field: ReadingView, _: UITraitCollection) in field.updateStyle()
      }
    }
  }

  func selects(_ range: NSRange) -> Bool {
    guard isFirstResponder else { return false }
    if #available(iOS 26, *) { return selectedRanges == [range] }
    return selectedRange == range
  }

  func textViewDidChangeSelection(_ textView: UITextView) {
    owner?.selectionVersion &+= 1
  }

  @available(iOS 26, *)
  func textView(
    _ view: UITextView, editMenuForTextInRanges ranges: [NSValue], suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    guard ranges.count == 1 else { return nil }
    return textView(
      view, editMenuForTextIn: ranges[0].rangeValue, suggestedActions: suggestedActions)
  }

  func textView(
    _ view: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    guard let owner, let choose = owner.readingAction(range) else { return nil }
    let action = UIAction(title: owner.editReadingTitle) { _ in choose() }
    return UIMenu(children: suggestedActions + [action])
  }

  func setReturnKey(_ key: ReadingReturnKey) {
    let type: UIReturnKeyType = key == .next ? .next : .default
    guard returnKey != key || returnKeyType != type else { return }
    returnKey = key
    returnKeyType = type
    isScrollEnabled = key == .newline
    if !isScrollEnabled { contentOffset = .zero }
    pasteDelegate = key == .next ? self : nil
    if key == .newline, reported != .zero {
      reported = .zero
      owner?.events.intrinsicSize(.zero)
    }
    setNeedsLayout()
    if isFirstResponder { reloadInputViews() }
  }

  func invalidateFit() {
    guard returnKey == .next else { return }
    needsFit = true
    setNeedsLayout()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let width = bounds.width
    guard returnKey == .next, width > 0, needsFit || width != reported.width else { return }
    needsFit = false
    let fit = sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
    let size = CGSize(width: width, height: ceil(fit.height))
    guard size != reported else { return }
    reported = size
    owner?.events.intrinsicSize(size)
  }

  override func insertText(_ text: String) {
    // A raw Return reached the view without the input method consuming it.
    if returnKey == .next, markedTextRange != nil, text == "\n" || text == "\r" {
      return unmarkText()
    }
    if shouldInsert(text, in: selectedRange) { super.insertText(text) }
  }

  // UIKit can insert a dictated phrase without consulting the delegate.
  override func insertText(_ text: String, alternatives: [String], style: UITextAlternativeStyle) {
    guard returnKey == .next else {
      return super.insertText(text, alternatives: alternatives, style: style)
    }
    super.insertText(singleValue(text), alternatives: alternatives.map(singleValue), style: style)
  }

  func textView(
    _ textView: UITextView, shouldChangeTextIn range: NSRange, replacementText text: String
  ) -> Bool {
    shouldInsert(text, in: range)
  }

  private func shouldInsert(_ text: String, in range: NSRange) -> Bool {
    guard returnKey == .next else { return true }
    if text == "\n" || text == "\r" {
      guard markedTextRange == nil else { return true }
      if range.length == 0 {
        if let document = owner?.commit() { try? owner?.emitSubmitted(document) }
        return false
      }
    }
    let value = singleValue(text)
    guard value != text else { return true }
    if let start = position(from: beginningOfDocument, offset: range.location),
      let end = position(from: start, offset: range.length),
      let target = textRange(from: start, to: end)
    {
      replace(target, withText: value)
    }
    return false
  }

  private func singleValue(_ text: String) -> String {
    text.filter { !$0.isNewline }
  }

  // A pasted line break never submits the form, even on its own.
  func textPasteConfigurationSupporting(
    _ field: any UITextPasteConfigurationSupporting, performPasteOf text: NSAttributedString,
    to range: UITextRange
  ) -> UITextRange {
    let value = singleValue(text.string)
    guard !value.isEmpty || !range.isEmpty else { return range }
    let start = range.start
    replace(range, withText: value)
    guard let end = position(from: start, offset: value.utf16.count) else { return range }
    return textRange(from: start, to: end) ?? range
  }

  @available(iOS, deprecated: 17)
  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    if #unavailable(iOS 17),
      previous?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory
    {
      updateStyle()
    }
  }

  func updateStyle(replacingText text: String? = nil) {
    let font = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traitCollection)
    let style = NSMutableParagraphStyle()
    style.lineSpacing = ceil(font.pointSize / 2)
    textContainerInset.top = 8 + style.lineSpacing
    base = [
      .font: font, .paragraphStyle: style, .foregroundColor: UIColor.label,
    ]
    if let text {
      textStorage.setAttributedString(NSAttributedString(string: text, attributes: base))
    } else {
      textStorage.addAttributes(base, range: NSRange(0..<textStorage.length))
    }
    typingAttributes = base
    invalidateFit()
  }

  nonisolated func textStorage(
    _ textStorage: NSTextStorage, willProcessEditing mask: NSTextStorage.EditActions,
    range: NSRange, changeInLength delta: Int
  ) {
    guard mask.contains(.editedCharacters) else { return }
    let prefix = range.location
    let suffix = textStorage.length - NSMaxRange(range)
    MainActor.assumeIsolated {
      owner?.edited(prefix: prefix, suffix: suffix)
    }
  }

  func textViewDidChange(_ textView: UITextView) {
    owner?.commit()
  }

  override func unmarkText() {
    super.unmarkText()
    owner?.commit()
  }
}
