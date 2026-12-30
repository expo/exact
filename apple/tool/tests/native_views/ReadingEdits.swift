import CoreText
import ExactAppModules
import LocalReadingEditor
import UIKit

@main struct ReadingEdits {
  struct Change<T: Decodable>: Decodable {
    enum CodingKeys: String, CodingKey {
      case event = "exact:event"
      case args
    }
    let event: String
    let args: [T]
  }

  @MainActor static func main() throws {
    let window = UIWindow(frame: UIScreen.main.bounds)
    let root = UIViewController()
    window.rootViewController = root
    window.makeKeyAndVisible()
    var edits = [ReadingDocument]()
    var submissions = [ReadingDocument]()
    var requests = [ReadingSelection]()
    var sizes = [CGSize]()
    let events = ExactNativeEvents(
      emit: { _, value in
        let data = Data(value.utf8)
        if let request = try? JSONDecoder().decode(Change<ReadingSelection>.self, from: data) {
          precondition(request.event == "editReading")
          requests.append(request.args[0])
          return
        }
        let change = try! JSONDecoder().decode(Change<ReadingDocument>.self, from: data)
        switch change.event {
        case "changed": edits.append(change.args[0])
        case "submitted": submissions.append(change.args[0])
        default: preconditionFailure(change.event)
        }
      }, onIntrinsicSize: { sizes.append($0) })
    let initial = ReadingDocument(
      text: "🌱生の声を生かす",
      readings: [
        Reading(start: 2, end: 3, reading: "なま"),
        Reading(start: 6, end: 7, reading: "い"),
      ], revision: 0)
    func props(_ document: ReadingDocument, key: String = "newline") throws -> [String: String] {
      [
        "editReadingTitle": "Edit Reading",
        "document": String(decoding: try JSONEncoder().encode(document), as: UTF8.self),
        "returnKey": key,
      ]
    }
    let provider = LocalReadingEditorProvider()
    let widget = try provider.views["reading-editor"]!.create(
      module: provider.init(context: ExactModuleContext()), props: props(initial),
      events: events)
    let field = widget.view as! UITextView
    field.traitOverrides.preferredContentSizeCategory = .large
    field.frame = CGRect(x: 0, y: 100, width: 320, height: 180)
    root.view.addSubview(field)
    defer { widget.destroy() }
    precondition(field.becomeFirstResponder())
    field.selectedRange = NSRange(2..<2)
    field.insertText("今")
    let first = Reading(start: 3, end: 4, reading: "なま")
    let second = Reading(start: 7, end: 8, reading: "い")
    let inserted = ReadingDocument(text: "🌱今生の声を生かす", readings: [first, second], revision: 1)
    precondition(edits == [inserted])
    let key = NSAttributedString.Key(kCTRubyAnnotationAttributeName as String)
    func annotated(_ offset: Int) -> Bool {
      field.textStorage.attribute(key, at: offset, effectiveRange: nil) != nil
    }
    for (span, value, kept) in [(7..<8, "活", [first]), (3..<8, "生の声を活", [])] {
      let count = edits.count
      field.selectedRange = NSRange(span)
      if span.count == 1 {
        field.insertText(value)
      } else {
        field.setMarkedText("せい", selectedRange: NSRange(2..<2))
        try widget.setProps(props(inserted))
        precondition(field.markedTextRange != nil && edits.count == count)
        field.setMarkedText(value, selectedRange: NSRange(5..<5))
        precondition(edits.count == count)
        field.unmarkText()
      }
      precondition(field.selectedRange == NSRange(8..<8))
      precondition(edits.count == count + 1 && edits.last!.readings == kept)
      precondition(edits.last!.text == "🌱今生の声を活かす")
      precondition(!annotated(7) && annotated(3) == !kept.isEmpty)
      try widget.setProps(props(edits.last!))
      field.undoManager!.undo()
      precondition(field.text == inserted.text && annotated(3) && annotated(7))
      precondition(edits.count == count + 2 && edits.last!.readings == inserted.readings)
      precondition(edits.last!.revision == Double(edits.count))
    }
    field.undoManager!.redo()
    precondition(edits.count == 6 && edits.last!.readings.isEmpty)
    field.undoManager!.undo()
    field.selectedRange = NSRange(7..<8)
    field.setMarkedText("い", selectedRange: NSRange(1..<1))
    field.insertText("活")
    precondition(edits.count == 8 && edits.last!.readings == [first])
    field.undoManager!.undo()
    field.selectedRange = NSRange(7..<8)
    field.insertText("生")
    precondition(edits.count == 10 && edits.last!.readings == [first])
    field.undoManager!.undo()
    precondition(annotated(7))
    let reset = ReadingDocument(text: inserted.text, readings: [second], revision: 12)
    field.setMarkedText("なま", selectedRange: NSRange(2..<2))
    try widget.setProps(props(reset))
    precondition(field.markedTextRange != nil)
    field.unmarkText()
    precondition(edits.count == 11 && !field.undoManager!.canUndo)
    precondition(field.text == inserted.text && !annotated(3) && annotated(7))
    precondition(field.textStorage.attribute(.font, at: 3, effectiveRange: nil) != nil)

    // Replacing the document twice must leave the next edit reversible.
    try widget.setProps(props(ReadingDocument(text: "別", readings: [], revision: 13)))
    try widget.setProps(
      props(ReadingDocument(text: initial.text, readings: initial.readings, revision: 14)))
    let pending = ReadingDocument(text: "別", readings: [], revision: 20)
    func insertNow() {
      field.selectedRange = NSRange(2..<2)
      field.insertText("今")
      precondition(field.text == inserted.text && edits.last!.readings == inserted.readings)
      precondition(annotated(3) && annotated(7))
    }
    insertNow()
    let history = field.undoManager!
    history.undo()
    precondition(!history.canUndo && field.text == initial.text && annotated(2) && annotated(6))
    history.redo()
    precondition(!history.canRedo && field.text == inserted.text && annotated(3) && annotated(7))
    precondition(
      edits.suffix(3).map(\.readings) == [inserted.readings, initial.readings, inserted.readings])

    // Undo during conversion abandons its range and any queued app update.
    for update in [nil, pending] {
      field.selectedRange = NSRange(7..<8)
      field.setMarkedText("い", selectedRange: NSRange(1..<1))
      if let update { try widget.setProps(props(update)) }
      precondition(field.markedTextRange != nil)
      field.undoManager!.undo()
      precondition(field.markedTextRange == nil && field.text == initial.text)
      precondition(edits.last!.readings == initial.readings)
      if let update {
        precondition(edits.last!.revision > update.revision)
        try widget.setProps(props(update))
      }
      insertNow()
    }

    // Even if Undo restores the exact marked string, the mark must end.
    field.selectedRange = NSRange(7..<8)
    field.insertText("活")
    field.selectedRange = NSRange(7..<8)
    field.setMarkedText("生", selectedRange: NSRange(1..<1))
    precondition(field.markedTextRange != nil)
    field.undoManager!.undo()
    precondition(field.markedTextRange == nil && annotated(7))

    let count = edits.count
    field.selectedRange = NSRange(2..<2)
    field.setMarkedText("い", selectedRange: NSRange(1..<1))
    precondition(field.markedTextRange != nil)
    field.deleteBackward()
    precondition(field.markedTextRange == nil && field.text == inserted.text)
    precondition(edits.count == count)
    field.undoManager!.undo()
    precondition(field.text == initial.text && !field.undoManager!.canUndo)

    field.selectedRange = NSRange(6..<7)
    field.traitOverrides.preferredContentSizeCategory = .accessibilityExtraExtraExtraLarge
    field.updateTraitsIfNeeded()
    let font = field.textStorage.attribute(.font, at: 2, effectiveRange: nil) as! UIFont
    let style =
      field.textStorage.attribute(.paragraphStyle, at: 2, effectiveRange: nil) as! NSParagraphStyle
    let size = UIFont.preferredFont(forTextStyle: .body, compatibleWith: field.traitCollection)
      .pointSize
    precondition(
      font.pointSize == size && style.lineSpacing == ceil((font.ascender - font.descender) / 2))
    precondition(field.textContainerInset.top == 8 + style.lineSpacing)
    precondition(annotated(2) && annotated(6) && field.selectedRange == NSRange(6..<7))
    precondition(edits.count == count + 1)

    // Supply the attributed replacement a rich paste can deliver to text storage.
    let paste = NSAttributedString(
      string: "活",
      attributes: [.font: UIFont.systemFont(ofSize: 84), .foregroundColor: UIColor.red])
    field.textStorage.replaceCharacters(in: field.selectedRange, with: paste)
    field.delegate?.textViewDidChange?(field)
    let attributes = field.textStorage.attributes(at: 6, effectiveRange: nil)
    precondition(edits.last!.text == "🌱生の声を活かす" && edits.last!.readings == [initial.readings[0]])
    precondition(
      attributes[.font] as? UIFont == font && attributes[.foregroundColor] as? UIColor == .label)
    precondition(
      (attributes[.paragraphStyle] as? NSParagraphStyle)?.lineSpacing == style.lineSpacing)
    history.undo()

    // Simulate a conversion that expands in either direction after the mark grows by one.
    insertNow()
    for start in [3, 7] {
      let prior = edits.count
      field.selectedRange = NSRange(location: start, length: 1)
      field.setMarkedText("せい", selectedRange: NSRange(2..<2))
      precondition(field.markedTextRange != nil && edits.count == prior)
      field.textStorage.replaceCharacters(in: NSRange(3..<9), with: "生の声を活")
      field.unmarkText()
      precondition(edits.count == prior + 1 && edits.last!.text == "🌱今生の声を活かす")
      precondition(edits.last!.readings.isEmpty && !annotated(3) && !annotated(7))
      history.undo()
      precondition(field.text == inserted.text && annotated(3) && annotated(7))
    }

    // A correction and the preceding insertion each occupy one undo step.
    let revision = edits.last!.revision
    let caret = field.selectedRange
    func correct(_ revision: Double, _ reading: String, start: Double = 7) throws {
      try widget.command(
        "correctReading",
        args: ["revision": revision, "start": start, "end": 8, "reading": reading])
    }
    func check(_ offset: Double, _ expected: ReadingDocument, ruby: String) {
      precondition(edits.last!.revision == revision + offset)
      precondition(edits.last!.text == expected.text && edits.last!.readings == expected.readings)
      let position = Int(expected.readings[1].start)
      let annotation = field.textStorage.attribute(key, at: position, effectiveRange: nil)
      precondition(
        CTRubyAnnotationGetTextForPosition(annotation as! CTRubyAnnotation, .before) as String?
          == ruby)
    }
    let corrected = ReadingDocument(
      text: inserted.text, readings: [first, Reading(start: 7, end: 8, reading: "せい")],
      revision: revision + 1)
    let before = edits.count
    try correct(revision - 1, "古い")
    try correct(revision, "い")
    try correct(revision, "")
    try correct(revision, "せい", start: 6)
    try correct(revision, "せい")
    precondition(edits.count == before + 1 && field.selectedRange == caret)
    check(1, corrected, ruby: "せい")
    try widget.setProps(props(corrected))
    history.undo()
    check(2, inserted, ruby: "い")
    try correct(revision, "古い")
    history.undo()
    check(3, initial, ruby: "い")
    history.redo()
    check(4, inserted, ruby: "い")
    history.redo()
    check(5, corrected, ruby: "せい")
    precondition(edits.count == before + 5 && !history.canRedo)

    field.selectedRange = NSRange(3..<4)
    field.setMarkedText("声", selectedRange: NSRange(1..<1))
    try correct(revision + 5, "古い")
    precondition(field.markedTextRange != nil && edits.count == before + 5)
    field.unmarkText()
    try correct(revision + 5, "古い")
    precondition(edits.count == before + 6 && edits.last!.readings.last == corrected.readings.last)
    let expression = ReadingDocument(
      text: inserted.text, readings: inserted.readings, revision: revision + 7)
    try widget.setProps(props(expression))
    precondition(!history.canUndo && !history.canRedo)

    // A form assigns only the width. Apply each reported height as the parent would.
    field.frame.size.height = 44
    field.layoutIfNeeded()
    field.contentOffset.y = 24
    precondition(field.contentOffset.y > 0)
    try widget.setProps(props(expression, key: "next"))
    precondition(field.contentOffset == .zero)
    field.traitOverrides.preferredContentSizeCategory = .large
    field.updateTraitsIfNeeded()
    func fit(_ width: CGFloat) -> CGFloat {
      field.frame.size.width = width
      field.layoutIfNeeded()
      let size = sizes.last ?? .zero
      precondition(size.width == width && size.height > 0, "missing size at \(width): \(sizes)")
      let reports = sizes.count
      field.frame.size = size
      field.layoutIfNeeded()
      precondition(sizes.count == reports && field.contentSize.height <= size.height + 1)
      return size.height
    }
    let wide = fit(320)
    let narrow = fit(112)
    field.traitOverrides.preferredContentSizeCategory = .accessibilityLarge
    field.updateTraitsIfNeeded()
    let large = fit(112)
    precondition(wide < narrow && narrow < large && annotated(3) && annotated(7))
    precondition(!field.isScrollEnabled && field.returnKeyType == .next)
    field.selectedRange = NSRange(0..<7)
    field.deleteBackward()
    let short = fit(112)
    precondition(short < large && annotated(0))
    history.undo()
    precondition(fit(112) == large)

    let prior = edits.count
    field.selectedRange = NSRange(7..<7)
    field.setMarkedText("へんかんちゅう", selectedRange: NSRange(7..<7))
    precondition(fit(112) > large && edits.count == prior)
    field.setMarkedText("", selectedRange: NSRange(0..<0))
    field.unmarkText()
    precondition(fit(112) == large && edits.count == prior)

    field.selectedRange = NSRange(7..<8)
    field.setMarkedText("かつ", selectedRange: NSRange(2..<2))
    field.setMarkedText("活", selectedRange: NSRange(1..<1))
    precondition(field.markedTextRange != nil && edits.count == prior)
    field.insertText("\n")
    let committed = ReadingDocument(
      text: "🌱今生の声を活かす", readings: [first], revision: expression.revision + 3)
    precondition(field.isFirstResponder && field.markedTextRange == nil && submissions.isEmpty)
    precondition(edits.count == prior + 1 && edits.last == committed)
    field.insertText("\n")
    precondition(submissions == [committed] && field.text == committed.text)
    precondition(edits.count == prior + 1)

    // A keyboard can also propose Return through the text view delegate.
    func propose(_ text: String, in range: NSRange) -> Bool {
      field.delegate!.textView!(field, shouldChangeTextIn: range, replacementText: text)
    }
    field.selectedRange = NSRange(7..<8)
    field.setMarkedText("せい", selectedRange: NSRange(2..<2))
    precondition(propose("\r", in: field.selectedRange))
    precondition(field.isFirstResponder && field.markedTextRange != nil)
    precondition(submissions == [committed] && edits.count == prior + 1)
    field.setMarkedText("生", selectedRange: NSRange(1..<1))
    field.unmarkText()
    precondition(submissions == [committed] && edits.count == prior + 2)
    let restored = edits.last!
    precondition(restored.text == inserted.text && restored.readings == [first])
    try widget.setProps(props(restored, key: "next"))
    field.returnKeyType = .default
    precondition(!propose("\r", in: field.selectedRange))
    precondition(submissions == [committed, restored] && edits.count == prior + 2)

    try widget.setProps(props(restored, key: "next"))
    precondition(field.returnKeyType == .next)

    func pasteText(_ text: String) {
      _ = field.pasteDelegate?.textPasteConfigurationSupporting?(
        field, performPasteOf: NSAttributedString(string: text), to: field.selectedTextRange!)
    }
    field.selectedRange = NSRange(0..<0)
    pasteText("\n")
    pasteText("朝\r\n\u{2028}夜\u{2029}")
    precondition(edits.count == prior + 3 && edits.last!.text == "朝夜" + inserted.text)
    field.selectedRange = NSRange(0..<2)
    pasteText("\n")
    precondition(edits.count == prior + 4 && edits.last!.text == restored.text)
    precondition(edits.last!.readings == restored.readings)

    field.selectedRange = NSRange(4..<6)
    field.insertText("昼\n\u{2029}夜", alternatives: ["夜"], style: .lowConfidence)
    precondition(edits.count == prior + 5 && edits.last!.text == "🌱今生昼夜を生かす")

    // A replacement can target text away from the caret.
    field.selectedRange = NSRange(0..<0)
    for (text, expected) in [("朝\n夜", "🌱今生朝夜を生かす"), ("\r\n", "🌱今生を生かす")] {
      let count = edits.count
      precondition(!propose(text, in: NSRange(4..<6)))
      precondition(edits.count == count + 1 && edits.last!.text == expected)
      precondition(edits.last!.readings == [first] && annotated(3))
    }

    // A break over a selection replaces that selection with the empty string.
    for text in ["\n", "\r"] {
      for useDelegate in [true, false] {
        let count = edits.count
        field.selectedRange = NSRange(3..<4)
        if useDelegate {
          precondition(!propose(text, in: field.selectedRange))
        } else {
          field.insertText(text)
        }
        precondition(edits.count == count + 1 && edits.last!.text == "🌱今を生かす")
        precondition(edits.last!.readings.isEmpty && submissions.count == 2)
        history.undo()
        precondition(annotated(3))
      }
    }
    precondition(submissions.count == 2)
    try widget.setProps(props(edits.last!))
    field.layoutIfNeeded()
    precondition(sizes.last == .zero)
    precondition(field.isScrollEnabled && field.returnKeyType == .default)
    field.insertText("\n")
    precondition(edits.last!.text.contains("\n") && submissions.count == 2)

    func tokyo(_ readings: [Reading], revision: Double) throws {
      var styled = try props(ReadingDocument(text: "東京", readings: readings, revision: revision))
      styled["returnKey"] = "next"
      styled["lang"] = "ja"
      styled["fontFamily"] = "Hiragino Sans"
      styled["fontSize"] = "-exact-scaled(23px, -exact-body)"
      try widget.setProps(styled)
    }
    field.traitOverrides.preferredContentSizeCategory = .large
    field.updateTraitsIfNeeded()
    try tokyo([], revision: 101)
    let plain = fit(320)
    let language = NSAttributedString.Key(kCTLanguageAttributeName as String)
    let storage = field.textStorage
    let face = storage.attribute(.font, at: 0, effectiveRange: nil) as! UIFont
    precondition(face.pointSize == 23 && face.familyName == "Hiragino Sans")
    precondition(storage.attribute(language, at: 0, effectiveRange: nil) as? String == "ja")
    precondition(field.textContainerInset.top == 8)
    field.selectedRange = NSRange(0..<2)
    try tokyo([Reading(start: 0, end: 2, reading: "とうきょう")], revision: 102)
    let ruby = fit(320)
    precondition(ruby > plain && field.selectedRange == NSRange(0..<2))
    field.insertText("東京")
    precondition(fit(320) == plain && edits.last!.readings.isEmpty)
    history.undo()
    precondition(fit(320) == ruby && field.selectedRange == NSRange(0..<2))
    field.traitOverrides.preferredContentSizeCategory = .accessibilityLarge
    field.updateTraitsIfNeeded()
    let scaled = fit(320)
    let larger = storage.attribute(.font, at: 0, effectiveRange: nil) as! UIFont
    precondition(larger.pointSize > face.pointSize && larger.familyName == face.familyName)
    precondition(scaled > ruby && annotated(0) && field.selectedRange == NSRange(0..<2))
    precondition(history.canRedo)
    history.redo()
    precondition(fit(320) < scaled && !annotated(0) && history.canUndo)
    field.selectedRange = NSRange(2..<2)
    field.insertText("駅")
    precondition(storage.attribute(.font, at: 2, effectiveRange: nil) as? UIFont == larger)
    precondition(storage.attribute(language, at: 2, effectiveRange: nil) as? String == "ja")

    let pair = ReadingDocument(
      text: "🌱生と生",
      readings: [initial.readings[0], Reading(start: 4, end: 5, reading: "い")], revision: 200)
    try widget.setProps(props(pair))
    let copy = UIAction(title: "Copy") { _ in }
    func menu() -> UIMenu? {
      field.delegate?.textView?(
        field, editMenuForTextIn: field.selectedRange, suggestedActions: [copy])
    }
    field.selectedRange = NSRange(4..<5)
    let choices = menu()!
    precondition(choices.children.first === copy)
    let item = choices.children.last as! UIAction
    precondition(item.title == "Edit Reading")
    UIControl().sendAction(item)
    field.selectedRange = NSRange(2..<3)
    UIControl().sendAction(item)
    if #available(iOS 26, *) {
      let ranges = [NSRange(2..<3), NSRange(4..<5)]
      field.selectedRanges = ranges
      precondition(
        field.delegate?.textView?(
          field, editMenuForTextInRanges: ranges.map(NSValue.init(range:)), suggestedActions: [copy]
        ) == nil)
    }
    field.selectedRange = NSRange(4..<5)
    UIControl().sendAction(item)
    precondition(requests == [ReadingSelection(revision: 200, start: 4, end: 5, reading: "い")])
    let stale = menu()!.children.last as! UIAction
    let saved = requests[0]
    try widget.command(
      "correctReading",
      args: [
        "revision": saved.revision, "start": saved.start, "end": saved.end, "reading": "せい",
      ])
    precondition(edits.last?.readings.map(\.reading) == ["なま", "せい"])
    UIControl().sendAction(stale)
    precondition(requests.count == 1)
    field.setMarkedText("生", selectedRange: NSRange(0..<1))
    precondition(field.markedTextRange != nil && menu() == nil)
    field.unmarkText()

    let seed = Reading(start: 4, end: 5, reading: "せい")
    let added = Reading(start: 2, end: 3, reading: "なま")
    let base = ReadingDocument(text: "🌱生と生", readings: [seed], revision: 1000)
    try widget.setProps(props(base))
    let beforeTyping = edits.count
    field.selectedRange = NSRange(5..<5)
    field.insertText("活")
    field.selectedRange = NSRange(2..<3)
    for start in [1, 2] {
      try widget.command(
        "addReading", args: ["revision": 1001, "start": start, "end": 3, "reading": "なま"])
    }
    precondition(field.selectedRange == NSRange(2..<3) && annotated(2) && annotated(4))
    try widget.command("removeReading", args: ["revision": 1002, "start": 4, "end": 5])
    precondition(field.selectedRange == NSRange(2..<3) && annotated(2) && !annotated(4))
    for _ in 0..<3 { history.undo() }
    precondition(field.text == base.text && !history.canUndo && !annotated(2) && annotated(4))
    for _ in 0..<3 { history.redo() }
    precondition(field.text == "🌱生と生活" && !history.canRedo && annotated(2) && !annotated(4))
    let changes = edits.dropFirst(beforeTyping)
    precondition(changes.map(\.revision) == (1001...1009).map { Double($0) })
    precondition(
      changes.map(\.readings) == [
        [seed], [added, seed], [added], [added, seed], [seed], [seed], [seed], [added, seed],
        [added],
      ])
    print("passed")
  }
}
