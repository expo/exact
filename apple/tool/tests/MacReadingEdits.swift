import AppKit
import CoreText
import ExactAppModules

private final class Form: NSView {
  var receivedWheel = false
  override func scrollWheel(with event: NSEvent) { receivedWheel = true }
}

@main struct MacReadingEdits {
  struct Change<T: Decodable>: Decodable {
    enum CodingKeys: String, CodingKey {
      case event = "exact:event"
      case args
    }
    let event: String
    let args: [T]
  }

  @MainActor static func main() throws {
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: CGRect(x: 0, y: 0, width: 320, height: 180),
      styleMask: [.titled], backing: .buffered, defer: false)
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
    func props(_ doc: ReadingDocument) throws -> [String: String] {
      [
        "editReadingTitle": "Edit Reading",
        "document": String(decoding: try JSONEncoder().encode(doc), as: UTF8.self),
        "returnKey": "newline",
      ]
    }
    let widget = try ReadingEditorModule.views["reading-editor"]!.create(
      module: ReadingEditorModule(context: ExactModuleContext()), props: props(initial),
      events: events)
    let scroll = widget.view as! NSScrollView
    let field = scroll.documentView as! NSTextView
    let host = Form(frame: window.contentView!.bounds)
    window.contentView = host
    scroll.frame = host.bounds
    host.addSubview(scroll)
    let previous = NSTextField(frame: NSRect(x: 0, y: 0, width: 80, height: 24))
    host.addSubview(previous)
    window.autorecalculatesKeyViewLoop = false
    previous.nextKeyView = widget.keyView
    precondition(window.makeFirstResponder(previous))
    previous.currentEditor()!.insertTab(nil)
    precondition(window.firstResponder === field)
    window.makeFirstResponder(nil)
    precondition(widget.keyView === field && window.makeFirstResponder(widget.keyView))
    precondition(window.firstResponder === field)
    let fresh = Editor(events: events)
    let unconfigured = (fresh.view as! NSScrollView).documentView as! NSTextView
    precondition(unconfigured.textStorage!.delegate === unconfigured)
    fresh.destroy()
    defer { widget.destroy() }
    scroll.layoutSubtreeIfNeeded()
    precondition(field.visibleRect.width > 0 && field.visibleRect.height > 0)
    let history = field.undoManager!
    let undo = NSMenuItem(title: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
    let redo = NSMenuItem(title: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
    func perform(_ item: NSMenuItem) {
      precondition(field.validateUserInterfaceItem(item))
      precondition(window.firstResponder!.tryToPerform(item.action!, with: item))
    }
    precondition(!field.validateUserInterfaceItem(undo))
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
      perform(undo)
      precondition(field.string == inserted.text && annotated(3) && annotated(7))
      precondition(edits.last!.readings == inserted.readings)
      perform(redo)
      precondition(!field.validateUserInterfaceItem(redo))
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
    perform(undo)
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
    try widget.setProps(props(edits.last!))
    precondition(sizes.isEmpty)

    let long = String(repeating: "明日の天気", count: 90)
    field.insertText(long, replacementRange: NSRange(2..<2))
    scroll.layoutSubtreeIfNeeded()
    field.scrollToEndOfDocument(nil)
    precondition(scroll.contentView.bounds.minY > 0)
    try widget.setProps(form)
    scroll.layoutSubtreeIfNeeded()
    precondition(scroll.contentView.bounds.minY == 0)
    let wheel = CGEvent(
      scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1,
      wheel1: -50, wheel2: 0, wheel3: 0)!
    field.scrollWheel(with: NSEvent(cgEvent: wheel)!)
    precondition(host.receivedWheel && scroll.contentView.bounds.minY == 0)

    func height(_ width: CGFloat) -> CGFloat {
      scroll.setFrameSize(CGSize(width: width, height: 44))
      scroll.layoutSubtreeIfNeeded()
      precondition(sizes.last?.width == width)
      return sizes.last!.height
    }
    let wide = height(320)
    let narrow = height(112)
    precondition(narrow > wide && height(320) == wide)
    field.setSelectedRange(NSRange(2..<field.string.utf16.count))
    field.insertNewline(nil)
    precondition(field.string == "明日" && submissions.isEmpty)
    let short = height(320)
    precondition(short > 0 && short < wide)
    field.insertText(long, replacementRange: NSRange(2..<2))
    precondition(height(320) == wide)
    history.undo()
    precondition(height(320) == short)
    field.setSelectedRange(NSRange(2..<2))
    mark(2..<2)
    field.insertNewline(nil)
    precondition(!field.hasMarkedText() && field.string == "明日せい")
    precondition(window.firstResponder === field && submissions.isEmpty)
    history.undo()

    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    for text in ["\n", "今\r\n\u{2028}日\u{2029}"] {
      board.clearContents()
      board.setString(text, forType: .string)
      field.setSelectedRange(NSRange(2..<2))
      _ = field.readSelection(from: board, type: .string)
      precondition(field.string == (text == "\n" ? "明日" : "明日今日"))
    }
    field.setSelectedRange(NSRange(2..<4))
    board.clearContents()
    board.setString("\n", forType: .string)
    _ = field.readSelection(from: board, type: .string)
    precondition(field.string == "明日" && submissions.isEmpty)
    history.undo()
    field.insertText(NSAttributedString(string: "昨\n日"), replacementRange: NSRange(2..<4))
    precondition(field.string == "明日昨日")
    mark(2..<4)
    field.insertText("今\n日", replacementRange: field.markedRange())
    precondition(field.string == "明日今日" && submissions.isEmpty)
    field.setMarkedText("昨\n日", selectedRange: NSRange(3..<3), replacementRange: NSRange(2..<4))
    precondition(field.hasMarkedText())
    field.unmarkText()
    precondition(field.string == "明日昨日" && edits.last?.text == field.string)
    mark(2..<4)
    field.insertText(
      NSAttributedString(string: "今\u{2029}日"), replacementRange: field.markedRange())
    precondition(field.string == "明日今日")
    for line in ["\n", "\r"] {
      mark(2..<4)
      field.insertText(line, replacementRange: field.markedRange())
      precondition(!field.hasMarkedText() && field.string == "明日せい" && submissions.isEmpty)
      perform(undo)
    }
    mark(2..<4)
    let paste = "今\r\n日"
    board.clearContents()
    board.setString(paste, forType: .string)
    _ = field.readSelection(from: board, type: .string)
    precondition(!field.hasMarkedText() && field.string == "明日せい今日")
    mark(2..<6)
    precondition(!field.shouldChangeText(in: field.selectedRange(), replacementString: paste))
    precondition(!field.hasMarkedText() && field.string == "明日せい今日")
    precondition(edits.last?.text == field.string)
    field.insertNewline(nil)
    precondition(submissions == [edits.last!])
    try widget.setProps(props(edits.last!))
    precondition(sizes.last == .zero && scroll.hasVerticalScroller)
    field.insertNewline(nil)
    precondition(field.string == "明日せい今日\n")

    var empty = try props(ReadingDocument(text: "", readings: [], revision: 100))
    empty["returnKey"] = "next"
    try widget.setProps(empty)
    let font = NSFont.preferredFont(forTextStyle: .body)
    precondition(field.font == font && field.textColor == .labelColor)
    precondition(field.defaultParagraphStyle?.lineSpacing == 0)

    func tokyo(_ readings: [Reading], revision: Double) throws {
      var styled = try props(ReadingDocument(text: "東京", readings: readings, revision: revision))
      styled["returnKey"] = "next"
      styled["lang"] = "ja"
      styled["fontFamily"] = "Hiragino Sans"
      styled["fontSize"] = "-exact-scaled(23px, -exact-body)"
      try widget.setProps(styled)
    }
    try tokyo([], revision: 101)
    let plain = height(320)
    let language = NSAttributedString.Key(kCTLanguageAttributeName as String)
    let storage = field.textStorage!
    let face = storage.attribute(.font, at: 0, effectiveRange: nil) as! NSFont
    precondition(face.pointSize == 23 && face.familyName == "Hiragino Sans")
    precondition(storage.attribute(language, at: 0, effectiveRange: nil) as? String == "ja")
    precondition(field.textContainerInset.height == 8)
    field.setSelectedRange(NSRange(0..<2))
    try tokyo([Reading(start: 0, end: 2, reading: "とうきょう")], revision: 102)
    let ruby = height(320)
    precondition(ruby > plain && field.selectedRange() == NSRange(0..<2))
    field.insertText("東京", replacementRange: NSRange(0..<2))
    precondition(height(320) == plain && edits.last!.readings.isEmpty)
    history.undo()
    precondition(height(320) == ruby && field.selectedRange() == NSRange(0..<2))
    var restyled = try props(edits.last!)
    restyled["returnKey"] = "next"
    restyled["fontSize"] = "18px"
    try widget.setProps(restyled)
    precondition(field.selectedRange() == NSRange(0..<2) && history.canRedo)
    precondition(storage.attribute(language, at: 0, effectiveRange: nil) == nil)
    precondition(height(320) < ruby)
    try tokyo(edits.last!.readings, revision: edits.last!.revision)
    precondition(height(320) == ruby && history.canRedo)
    history.redo()
    field.insertText("駅", replacementRange: NSRange(2..<2))
    precondition(storage.attribute(.font, at: 2, effectiveRange: nil) as? NSFont == face)
    precondition(storage.attribute(language, at: 2, effectiveRange: nil) as? String == "ja")

    let pair = ReadingDocument(
      text: "🌱生と生",
      readings: [initial.readings[0], Reading(start: 4, end: 5, reading: "い")], revision: 200)
    try widget.setProps(props(pair))
    func menu() -> NSMenu {
      let rect = field.firstRect(forCharacterRange: field.selectedRange(), actualRange: nil)
      let point = NSPoint(x: rect.midX, y: rect.midY)
      let event = NSEvent.mouseEvent(
        with: .rightMouseDown, location: window.convertPoint(fromScreen: point),
        modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
      return field.menu(for: event)!
    }
    field.setSelectedRange(NSRange(4..<5))
    let choices = menu()
    precondition(choices.items.contains { $0.action == #selector(NSText.copy(_:)) })
    let item = choices.item(withTitle: "Edit Reading")!
    func choose() { precondition(NSApp.sendAction(item.action!, to: item.target, from: item)) }
    choose()
    field.setSelectedRange(NSRange(2..<3))
    choose()
    field.selectedRanges = [NSValue(range: NSRange(2..<3)), NSValue(range: NSRange(4..<5))]
    precondition(menu().item(withTitle: "Edit Reading") == nil)
    field.setSelectedRange(NSRange(4..<5))
    choose()
    precondition(requests == [ReadingSelection(revision: 200, start: 4, end: 5, reading: "い")])
    let stale = menu().item(withTitle: "Edit Reading")!
    let saved = requests[0]
    try widget.command(
      "correctReading",
      args: [
        "revision": saved.revision, "start": saved.start, "end": saved.end, "reading": "せい",
      ])
    precondition(edits.last?.readings.map(\.reading) == ["なま", "せい"])
    precondition(NSApp.sendAction(stale.action!, to: stale.target, from: stale))
    precondition(requests.count == 1)
    field.setMarkedText("生", selectedRange: NSRange(0..<1), replacementRange: NSRange(4..<5))
    precondition(field.hasMarkedText() && menu().item(withTitle: "Edit Reading") == nil)
    field.unmarkText()

    let seed = Reading(start: 2, end: 3, reading: "なま")
    let added = Reading(start: 4, end: 5, reading: "せい")
    let base = ReadingDocument(text: "🌱生と生", readings: [seed], revision: 1000)
    try widget.setProps(props(base))
    let beforeTyping = edits.count
    field.setSelectedRange(NSRange(5..<5))
    field.insertText("活", replacementRange: NSRange(5..<5))
    let selection = field.selectedRange()
    func add(_ revision: Double, start: Double = 4, value: String = "せい") throws {
      try widget.command(
        "addReading", args: ["revision": revision, "start": start, "end": 5, "reading": value])
    }
    func remove(_ revision: Double, end: Double = 3) throws {
      try widget.command("removeReading", args: ["revision": revision, "start": 2, "end": end])
    }
    func expect(_ step: Int, _ spans: [Reading], text: String = "🌱生と生活") {
      precondition(edits.count == beforeTyping + step)
      precondition(
        edits.last == ReadingDocument(text: text, readings: spans, revision: 1000 + Double(step)))
      precondition(
        field.string == text && annotated(2) == spans.contains(seed)
          && annotated(4) == spans.contains(added))
      if step != 6 { precondition(field.selectedRange() == selection) }
    }
    expect(1, [seed])
    try add(1000)
    try remove(1000)
    try add(1001, start: 2)
    try add(1001, value: "")
    try remove(1001, end: 4)
    expect(1, [seed])
    try add(1001)
    expect(2, [seed, added])
    try remove(1002)
    expect(3, [added])
    history.undo()
    expect(4, [seed, added])
    history.undo()
    expect(5, [seed])
    history.undo()
    expect(6, [seed], text: base.text)
    precondition(!history.canUndo)
    history.redo()
    expect(7, [seed])
    history.redo()
    expect(8, [seed, added])
    history.redo()
    expect(9, [added])
    precondition(!history.canRedo)
    mark(6..<6)
    try widget.command(
      "addReading", args: ["revision": 1009, "start": 2, "end": 3, "reading": "なま"])
    try widget.command("removeReading", args: ["revision": 1009, "start": 4, "end": 5])
    precondition(edits.count == beforeTyping + 9 && field.hasMarkedText())
  }
}
