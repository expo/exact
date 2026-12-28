import AppKit
import ExactAppModules

@main struct ReadingSentence {
  @MainActor static func main() throws {
    _ = NSApplication.shared
    var sizes: [CGSize] = []
    var messages: [String] = []
    let events = ExactNativeEvents(
      emit: { _, value in messages.append(value) }, onIntrinsicSize: { sizes.append($0) })
    let module = ReadingTextModule(context: ExactModuleContext())
    let runs = [
      ReadingRun(id: "tomorrow", base: "明日", reading: "あした", spans: []),
      ReadingRun(id: "topic", base: "は", reading: nil, spans: []),
      ReadingRun(
        id: "tokyo", base: "東京", reading: "とうきょう",
        spans: [
          ReadingSpan(id: "capital", start: 1, end: 2)
        ]),
      ReadingRun(id: "rest", base: "に行きます。", reading: nil, spans: []),
    ]
    var props = [
      "runs": String(decoding: try JSONEncoder().encode(runs), as: UTF8.self),
      "revealed": "[]", "scale": "0.45",
    ]
    let instance = try ReadingTextModule.views["reading-text"]!.create(
      module: module, props: props, events: events)
    let page = instance.view as! ReadingView
    let text = page.text
    let window = NSWindow(
      contentRect: CGRect(x: 0, y: 0, width: 320, height: 320),
      styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView!.addSubview(page)
    defer { window.orderOut(nil) }
    func fit(_ width: CGFloat) {
      page.frame.size = CGSize(width: width, height: 1)
      page.layoutSubtreeIfNeeded()
      precondition(sizes.last!.width == width && sizes.last!.height > 1)
      page.frame.size = sizes.last!
      page.layoutSubtreeIfNeeded()
    }
    fit(320)
    let wide = sizes.last!
    fit(75)
    precondition(sizes.last!.height > wide.height)
    let manager = text.textLayoutManager!
    func lines() -> [CGRect] {
      var boxes: [CGRect] = []
      manager.enumerateTextSegments(in: manager.documentRange, type: .standard, options: []) {
        _, box, _, _ in
        boxes.append(box)
        return true
      }
      return boxes
    }
    let hidden = lines()
    precondition(hidden.count > 1 && text.accessibilityHelp() == nil)
    precondition(instance.keyView === text)
    text.setSelectedRange(NSRange(location: 3, length: 0))
    text.moveRightAndModifySelection(nil)
    text.moveRightAndModifySelection(nil)
    let tokyo = NSRange(location: 3, length: 2)
    precondition(text.selectedRange() == tokyo)
    props["revealed"] = #"["tokyo"]"#
    props["highlighted"] = #"["capital"]"#
    props["highlightColor"] = "light-dark(#ffe08a, #6b5200)"
    try instance.setProps(props)
    page.layoutSubtreeIfNeeded()
    precondition(text.accessibilityHelp() == "東京 とうきょう")
    precondition(lines() == hidden && text.selectedRange() == tokyo)
    let store = text.textStorage!
    var range = NSRange()
    let ruby =
      store.attribute(
        NSAttributedString.Key(kCTRubyAnnotationAttributeName as String),
        at: 4, effectiveRange: &range) as! CTRubyAnnotation
    precondition(range == tokyo && CTRubyAnnotationGetSizeFactor(ruby) == 0.45)
    let a = manager.location(manager.documentRange.location, offsetBy: 4)!
    let b = manager.location(a, offsetBy: 1)!
    var capital = CGRect.zero
    manager.enumerateTextSegments(
      in: NSTextRange(location: a, end: b)!, type: .standard, options: []
    ) { _, box, _, _ in
      capital = box.offsetBy(dx: 0, dy: page.origin.y)
      return false
    }
    // Paint just the background so the selection cannot cover a missing highlight.
    let bitmap = CGContext(
      data: nil, width: Int(page.bounds.width), height: Int(page.bounds.height),
      bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    bitmap.translateBy(x: 0, y: page.bounds.height)
    bitmap.scaleBy(x: 1, y: -1)
    (instance as! Sentence).draw(bitmap, accent: .clear)
    let pixels = NSBitmapImageRep(cgImage: bitmap.makeImage()!)
    let x = Int(capital.midX)
    let y = Int(capital.midY)
    precondition(pixels.colorAt(x: x, y: y)!.alphaComponent == 1)
    precondition(pixels.colorAt(x: Int(capital.minX) - 2, y: y)!.alphaComponent == 0)
    precondition(pixels.colorAt(x: x, y: Int(capital.minY) - 1)!.alphaComponent == 0)

    let point = text.convert(CGPoint(x: capital.midX, y: capital.midY), to: nil)
    let number = window.windowNumber
    func event(_ type: NSEvent.EventType) -> NSEvent {
      NSEvent.mouseEvent(
        with: type, location: point, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: number, context: nil,
        eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    NSApp.postEvent(event(.leftMouseUp), atStart: true)
    text.mouseDown(with: event(.leftMouseDown))
    precondition(messages.count == 1 && messages[0].contains("capital"))
    let sentence = "明日は東京に行きます。"
    precondition(text.accessibilityValue() == sentence)
    text.selectAll(nil)
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    precondition(text.writeSelection(to: board, types: text.writablePasteboardTypes))
    precondition(board.string(forType: .string) == sentence)
    for (key, value) in [
      ("scale", "0"), ("highlightColor", "inherit"),
      ("runs", #"[{"id":"a","base":"か\u3099","spans":[{"id":"cut","start":0,"end":1}]}]"#),
    ] {
      var invalid = props
      invalid[key] = value
      do {
        try instance.setProps(invalid)
        preconditionFailure("accepted \(key)")
      } catch {
        precondition(String(describing: error).contains(key == "runs" ? "cut" : key))
      }
    }
    precondition(text.string == sentence)
  }
}
