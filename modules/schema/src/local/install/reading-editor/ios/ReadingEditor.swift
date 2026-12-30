import ExactAppModules
import UIKit

import enum ExactModules.ModuleCallError

final class ReadingEditorModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Editor.tag: Editor.factory { _, events in Editor(events: events) }]
  }
}

private final class Editor: LocalReadingEditor_ReadingEditor {
  private let field = ReadingView()
  override var view: UIView { field }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    field.prepare(self)
  }

  override func update(_ props: Props) throws {
    try field.receive(props.document)
    field.setReturnKey(props.returnKey)
  }

  override func perform(_ command: Command) throws {
    switch command {
    case .correctReading(let revision, let start, let end, let reading):
      field.correct(Reading(start: start, end: end, reading: reading), revision: revision)
    }
  }

  override func destroy() {
    field.owner = nil
    field.pasteDelegate = nil
    field.delegate = nil
    field.textStorage.delegate = nil
    field.resignFirstResponder()
    field.undoManager?.removeAllActions()
  }
}

private final class ReadingView: UITextView, UITextViewDelegate, NSTextStorageDelegate,
  UITextPasteDelegate
{
  weak var owner: Editor?
  private var returnKey: ReadingReturnKey = .newline
  private var reported = CGSize.zero
  private var needsFit = false
  private var document: ReadingDocument?
  private var untouched: (prefix: Int, suffix: Int)?
  private var base: [NSAttributedString.Key: Any] = [:]
  private var deferred: ReadingDocument?
  private let history = UndoManager()
  override var undoManager: UndoManager? { history }

  func prepare(_ editor: Editor) {
    owner = editor
    delegate = self
    textStorage.delegate = self
    if #available(iOS 17, *) {
      registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) {
        (field: ReadingView, _: UITraitCollection) in field.updateStyle()
      }
    }
    // UIKit's text-only registrations would split a conversion across undo steps.
    history.groupsByEvent = false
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

  private func invalidateFit() {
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
        commit()
        if let document { try? owner?.emitSubmitted(document) }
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

  func receive(_ next: ReadingDocument) throws {
    if let current = deferred ?? document, next.revision <= current.revision { return }
    guard next.isValid else {
      throw ModuleCallError.invalidArgument(
        field: "document",
        detail:
          "Use an integer revision and ordered, nonoverlapping readings on whole characters in UTF-16 offsets."
      )
    }
    if markedTextRange != nil {
      deferred = next
      return
    }
    reset(next)
  }

  func correct(_ replacement: Reading, revision: Double) {
    guard let before = document, before.revision == revision,
      markedTextRange == nil, untouched == nil, deferred == nil,
      !replacement.reading.isEmpty,
      let index = before.readings.firstIndex(where: {
        $0.start == replacement.start && $0.end == replacement.end
      }), before.readings[index].reading != replacement.reading
    else { return }

    var readings = before.readings
    readings[index] = replacement
    let next = ReadingDocument(text: before.text, readings: readings, revision: revision + 1)
    remember(before, selection: selectedRange)
    annotate(next)
    try? owner?.emitChanged(next)
  }

  private func reset(_ next: ReadingDocument) {
    history.removeAllActions()
    if history.isUndoRegistrationEnabled { history.disableUndoRegistration() }
    display(next, selection: selectedRange)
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

  private func updateStyle(replacingText text: String? = nil) {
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

  private func annotate(_ next: ReadingDocument) {
    document = next
    next.annotate(textStorage)
    invalidateFit()
  }

  private func display(_ next: ReadingDocument, selection: NSRange) {
    untouched = nil
    deferred = nil
    textStorage.delegate = nil
    if markedTextRange != nil { super.unmarkText() }
    if document == nil || !textStorage.string.utf16.elementsEqual(next.text.utf16) {
      updateStyle(replacingText: next.text)
    }
    let length = textStorage.length
    selectedRange = NSMaxRange(selection) <= length ? selection : NSRange(length..<length)
    annotate(next)
    textStorage.delegate = self
  }

  // insertText and marked text can bypass shouldChangeTextIn. Distances from
  // the two ends survive length changes as a conversion expands in either direction.
  nonisolated func textStorage(
    _ textStorage: NSTextStorage, willProcessEditing mask: NSTextStorage.EditActions,
    range: NSRange, changeInLength delta: Int
  ) {
    guard mask.contains(.editedCharacters) else { return }
    let prefix = range.location
    let suffix = textStorage.length - NSMaxRange(range)
    MainActor.assumeIsolated {
      invalidateFit()
      untouched = (
        min(untouched?.prefix ?? prefix, prefix), min(untouched?.suffix ?? suffix, suffix)
      )
    }
  }

  func textViewDidChange(_ textView: UITextView) {
    commit()
  }

  override func unmarkText() {
    super.unmarkText()
    commit()
  }

  private func commit() {
    guard markedTextRange == nil, let before = document else { return }
    if let incoming = deferred {
      reset(incoming)
      return
    }
    guard let (prefix, suffix) = untouched else { return }
    untouched = nil
    let range = NSRange(prefix..<(before.text.utf16.count - suffix))
    if range.length == 0 && textStorage.string.utf16.elementsEqual(before.text.utf16) { return }
    let next = before.applying(range, text: textStorage.string)
    remember(before, selection: range)
    textStorage.setAttributes(base, range: NSRange(prefix..<(textStorage.length - suffix)))
    annotate(next)
    try? owner?.emitChanged(next)
  }

  private func remember(_ previous: ReadingDocument, selection: NSRange) {
    if !history.isUndoRegistrationEnabled { history.enableUndoRegistration() }
    history.beginUndoGrouping()
    history.registerUndo(withTarget: self) { field in
      guard let current = field.document else { return }
      field.remember(current, selection: field.selectedRange)
      let restored = ReadingDocument(
        text: previous.text, readings: previous.readings,
        revision: (field.deferred ?? current).revision + 1)
      field.display(restored, selection: selection)
      try? field.owner?.emitChanged(restored)
    }
    history.endUndoGrouping()
    history.disableUndoRegistration()
  }
}
