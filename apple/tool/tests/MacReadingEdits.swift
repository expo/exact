import AppKit
import CoreText
import ExactAppModules

@main struct MacReadingEdits {
  struct Change: Decodable {
    enum CodingKeys: String, CodingKey {
      case event = "exact:event"
      case args
    }
    let event: String
    let args: [ReadingDocument]
  }

  @MainActor static func main() throws {
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: CGRect(x: 0, y: 0, width: 320, height: 180),
      styleMask: [.titled], backing: .buffered, defer: false)
    var edits = [ReadingDocument]()
    var submissions = [ReadingDocument]()
    var sizes = [CGSize]()
    let events = ExactNativeEvents(
      emit: { _, value in
        let change = try! JSONDecoder().decode(Change.self, from: Data(value.utf8))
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
    func props(_ doc: ReadingDocument) throws -> [String: String] {
      [
        "document": String(decoding: try JSONEncoder().encode(doc), as: UTF8.self),
        "returnKey": "newline",
      ]
    }
    let widget = try ReadingEditorModule.views["reading-editor"]!.create(
      module: ReadingEditorModule(context: ExactModuleContext()), props: props(initial),
      events: events)
    let scroll = widget.view as! NSScrollView
    let field = scroll.documentView as! NSTextView
    window.contentView = scroll
    defer { widget.destroy() }
    precondition(window.makeFirstResponder(field))
    scroll.layoutSubtreeIfNeeded()
    precondition(field.visibleRect.width > 0 && field.visibleRect.height > 0)
    let history = field.undoManager!
    let key = NSAttributedString.Key(kCTRubyAnnotationAttributeName as String)
    func annotated(_ index: Int) -> Bool {
      field.textStorage!.attribute(key, at: index, effectiveRange: nil) != nil
    }
    field.setSelectedRange(NSRange(2..<2))
    field.insertText("今", replacementRange: NSRange(2..<2))
    let first = Reading(start: 3, end: 4, reading: "なま")
    let second = Reading(start: 7, end: 8, reading: "い")
    let inserted = ReadingDocument(text: "🌱今生の声を生かす", readings: [first, second], revision: 1)
    precondition(edits == [inserted])
    func mark(_ range: Range<Int>) {
      field.setMarkedText("せい", selectedRange: NSRange(2..<2), replacementRange: NSRange(range))
      precondition(field.hasMarkedText())
    }
    for start in [nil, 3, 7] {
      let count = edits.count
      if let start {
        mark(start..<(start + 1))
        try widget.setProps(props(edits.last!))
        precondition(field.hasMarkedText() && edits.count == count)
        field.setMarkedText(
          "生の声を活", selectedRange: NSRange(5..<5), replacementRange: NSRange(3..<9))
        precondition(edits.count == count)
        field.unmarkText()
      } else {
        field.setSelectedRange(NSRange(7..<8))
        field.insertText("活", replacementRange: NSRange(7..<8))
      }
      precondition(field.string == "🌱今生の声を活かす" && field.selectedRange() == NSRange(8..<8))
      precondition(
        edits.count == count + 1 && edits.last!.readings == (start == nil ? [first] : []))
      precondition(annotated(3) == (start == nil) && !annotated(7))
      history.undo()
      precondition(field.string == inserted.text && annotated(3) && annotated(7))
      precondition(edits.last!.readings == inserted.readings)
      history.redo()
      precondition(edits.last!.readings == edits[count].readings && !annotated(7))
      history.undo()
      precondition(edits.last!.revision == Double(count + 4))
    }
    let count = edits.count
    mark(7..<8)
    field.insertText("活", replacementRange: field.markedRange())
    precondition(edits.count == count + 1 && edits.last!.readings == [first])
    history.undo()
    field.setSelectedRange(NSRange(7..<8))
    field.insertText("生", replacementRange: NSRange(7..<8))
    precondition(edits.last!.readings == [first] && !annotated(7))
    history.undo()
    precondition(annotated(7))
    mark(3..<4)
    let phrase = Reading(start: 0, end: 2, reading: "あした")
    try widget.setProps(props(ReadingDocument(text: "明日", readings: [phrase], revision: 20)))
    precondition(field.hasMarkedText())
    field.unmarkText()
    precondition(field.string == "明日" && !history.canUndo && edits.count == count + 4)
    for offset in [2, 1] {
      field.insertText("!", replacementRange: NSRange(offset..<offset))
      precondition(edits.last!.readings == (offset == 2 ? [phrase] : []))
      precondition(!annotated(offset))
      history.undo()
      precondition(field.string == "明日" && annotated(0))
    }

    field.insertText("今", replacementRange: NSRange(0..<0))
    mark(1..<3)
    let pending = ReadingDocument(text: "別", readings: [], revision: 40)
    try widget.setProps(props(pending))
    history.undo()
    precondition(!field.hasMarkedText() && field.string == "明日" && annotated(0))
    precondition(edits.last!.revision == 41)
    try widget.setProps(props(pending))
    precondition(field.string == "明日")
    try widget.command(
      "correctReading",
      args: [
        "revision": 41, "start": 0, "end": 2, "reading": "あす",
      ])
    precondition(edits.last!.readings.first?.reading == "あす")
    history.undo()
    precondition(edits.last!.readings == [phrase])

    var form = try props(edits.last!)
    form["returnKey"] = "next"
    try widget.setProps(form)
    scroll.layoutSubtreeIfNeeded()
    precondition((sizes.last?.height ?? 0) > 0)
    field.setSelectedRange(NSRange(2..<2))
    field.insertText("今\n日", replacementRange: NSRange(2..<2))
    precondition(field.string == "明日今日" && submissions.isEmpty)
    field.insertNewline(nil)
    precondition(submissions == [edits.last!])
  }
}
