extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("no window") }
    func check(_ ok: Bool, _ step: String) { if !ok { fatalError(step) } }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ step: String, _ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(5)
      repeat {
        if Date() > limit {
          let view = find("draft").flatMap { host.views[$0] as? SceneTextAreaScroll }?.textArea
          fatalError(
            "\(step) \(String(describing: view?.subviews)) \(String(describing: view?.string))")
        }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.03))
      } while !ready()
    }
    until("open") { find("draft") != nil && macEditsSettled(host) }
    let id = find("draft")!
    let editor = (host.views[id] as! SceneTextAreaScroll).textArea
    // AppKit tracks a button only while its window is ordered.
    window.orderBack(nil)
    defer { window.orderOut(nil) }
    let original = editor.string
    let selected = (original as NSString).range(of: "Book")
    _ = window.makeFirstResponder(nil)
    let responder = window.firstResponder
    editor.setSelectedRange(selected)
    func boxes() -> [NSButton] {
      window.layoutIfNeeded()
      return (editor.accessibilityChildren() ?? []).compactMap { $0 as? NSButton }
        .filter { $0.accessibilityRole() == .checkBox }.sorted { $0.frame.minY < $1.frame.minY }
    }
    until("missing task checkboxes") { boxes().count == 3 }
    let marks = editor.subviews.filter { $0 is MarkdownMarkerView }
    let dots = marks.filter { $0.frame.height == $0.frame.width && !$0.frame.isEmpty }
    let bars = marks.filter { $0.frame.height > $0.frame.width }
    check(dots.count == 2 && bars.count == 7, "missing bullets or bars")
    if dots.count == 2 {
      check(
        dots[0].frame.midX < editor.bounds.midX && dots[1].frame.midX > editor.bounds.midX,
        "bullet direction")
    }
    if bars.count == 7 {
      check(
        bars[1].frame.midX < editor.bounds.midX && bars[2].frame.midX > editor.bounds.midX,
        "quote direction")
      check(
        bars[0].frame.maxX <= boxes()[2].frame.minX
          && bars[0].frame.intersects(boxes()[2].frame.insetBy(dx: -30, dy: 0)),
        "quoted task overlaps its bar")
      for i in [3, 5] {
        check(
          bars[i].frame.maxX < bars[i + 1].frame.minX
            && bars[i].frame.midY == bars[i + 1].frame.midY, "nested quote")
      }
    }
    for mark in marks {
      let point = CGPoint(x: mark.frame.midX, y: mark.frame.midY)
      check(
        editor.hitTest(editor.convert(point, to: editor.superview)) === editor,
        "mark intercepted press")
    }
    let crlf = MarkdownStyle("first\r\n>> text\r\n> > text\r\n> - [x] Milk", nil)
    check(crlf?.markers.map { $0.range.location } == [7, 8, 16, 18, 26], "CRLF quote positions")
    let previous = window.appearance
    var light: CGColor?
    for name in [NSAppearance.Name.aqua, .darkAqua] {
      window.appearance = NSAppearance(named: name)
      window.display()
      let bar = editor.subviews.first { $0 is MarkdownMarkerView && $0.frame.width == 2 }
      let ink = bar?.layer?.backgroundColor
      check(ink != nil && ink != light, "quote bar did not follow appearance")
      light = ink
      let box = boxes()[1]
      let pixels = box.bitmapImageRepForCachingDisplay(in: box.bounds)!
      box.cacheDisplay(in: box.bounds, to: pixels)
      var fill = 0
      var tick = 0
      // Sample inside the square so its transparent corners cannot count as a check.
      let x = pixels.pixelsWide / 2
      let y = pixels.pixelsHigh / 2
      let radius = Int(5 * CGFloat(pixels.pixelsWide) / box.bounds.width)
      for i in (x - radius)...(x + radius) {
        for j in (y - radius)...(y + radius) {
          guard let c = pixels.colorAt(x: i, y: j)?.usingColorSpace(.sRGB), c.alphaComponent > 0.8
          else { continue }
          if c.redComponent > 0.8 && c.greenComponent < 0.45 { fill += 1 }
          if c.redComponent < 0.25 && c.greenComponent < 0.25 && c.blueComponent < 0.25 {
            tick += 1
          }
        }
      }
      check(fill > 10 && tick > 2, "task in \(name) has \(fill) red and \(tick) check pixels")
    }
    window.appearance = previous
    let first = boxes()[0]
    check(boxes()[1].contentTintColor?.usingColorSpace(.sRGB)?.redComponent == 1, "task accent")
    check(first.frame.height >= 24 && first.state == .off && boxes()[1].state == .on, "task states")
    check(
      first.accessibilityValue() as? Bool == false
        && boxes()[1].accessibilityValue() as? Bool == true, "spoken states")
    check(
      first.accessibilityLabel() == "Send the notes to everyone who came to the meeting",
      "task name")
    check(
      boxes()[1].accessibilityLabel() == "Book the rooms",
      "task label includes markup or continuation")
    check(first.frame.maxY <= boxes()[1].frame.minY, "adjacent task targets overlap")
    let screen = editor.firstRect(
      forCharacterRange: (original as NSString).range(of: "Send"), actualRange: nil)
    let word = editor.convert(window.convertFromScreen(screen), from: nil)
    func hit(_ x: CGFloat) -> NSView? {
      editor.hitTest(editor.convert(NSPoint(x: x, y: word.midY), to: editor.superview))
    }
    let end = editor.firstRect(
      forCharacterRange: (original as NSString).range(of: "meeting"), actualRange: nil)
    let last = editor.convert(window.convertFromScreen(end), from: nil)
    check(last.minY > word.minY && first.frame.maxY <= last.midY, "box covers a wrapped line")
    let ink =
      editor.textStorage?.attribute(
        .foregroundColor, at: (original as NSString).range(of: "[ ]").location, effectiveRange: nil)
      as? NSColor
    check(ink == .clear, "task source visible")
    check(hit(word.midX) === editor, "box covers the words")
    check(hit(word.minX - 2) === first, "gutter misses the box")
    func press(_ box: NSButton) {
      let point = box.convert(NSPoint(x: box.bounds.maxX - 2, y: box.bounds.midY), to: nil)
      func event(_ type: NSEvent.EventType) -> NSEvent {
        NSEvent.mouseEvent(
          with: type, location: point, modifierFlags: [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
      }
      NSApp.postEvent(event(.leftMouseUp), atStart: true)
      check(host.contentHit(at: point) === box, "window misses checkbox")
      window.sendEvent(event(.leftMouseDown))
      if let up = window.nextEvent(
        matching: .leftMouseUp, until: .distantPast, inMode: .eventTracking, dequeue: true)
      {
        window.sendEvent(up)
      }
    }
    let checked = original.replacingOccurrences(of: "[ ]", with: "[x]")
    func ticked() -> Bool {
      editor.string == checked && editor.selectedRange() == selected
        && window.firstResponder === responder
    }
    // Disconnect the action to reproduce a box that draws but cannot edit.
    let action = first.action
    first.action = nil
    press(first)
    check(!ticked(), "the test accepted a disconnected checkbox")
    first.action = action
    press(first)
    check(
      ticked(),
      "press made \(editor.string.debugDescription) with \(editor.selectedRange()), focus held \(window.firstResponder === responder)"
    )
    func delivered(_ count: Int, _ text: String) -> Bool {
      host.snapshot?.text(id) == text && host.snapshot?.text(find("edits")!) == "\(count)"
        && macEditsSettled(host)
    }
    until("one input") { delivered(1, checked) && boxes().first?.state == .on }
    check(window.makeFirstResponder(editor), "focus for undo")
    editor.undo(nil)
    until("one undo") { delivered(2, original) && boxes().first?.state == .off }
    check(editor.selectedRange() == selected, "undo moved the selection")
    check(boxes()[1].accessibilityPerformPress(), "VoiceOver press")
    until("clear the capital X") {
      delivered(3, original.replacingOccurrences(of: "[X]", with: "[ ]"))
    }
    check(window.firstResponder === editor && editor.selectedRange() == selected, "focused press")
    editor.undo(nil)
    until("undo restores the capital X") { delivered(4, original) && boxes()[1].state == .on }
    check(host.performAccessiblePress(find("blue")!), "change ancestor accent")
    until("task accent stayed red") {
      boxes()[1].contentTintColor?.usingColorSpace(.sRGB)?.blueComponent == 1
    }
    check(window.makeFirstResponder(editor), "focus to reveal marks")
    let bullet = (original as NSString).range(of: "- Bread").location
    let quote = (original as NSString).range(of: "> Tea").location
    editor.setSelectedRange(NSRange(bullet..<(quote + 2)))
    until("selected marks stayed hidden") {
      window.layoutIfNeeded()
      return editor.subviews.filter { $0 is MarkdownMarkerView }.count < marks.count
        && [bullet, quote].allSatisfy { offset in
          (editor.textStorage?.attribute(.foregroundColor, at: offset, effectiveRange: nil)
            as? NSColor)?.alphaComponent ?? 0 > 0
        }
    }
    editor.isEditable = false
    check(!boxes()[0].accessibilityPerformPress() && editor.string == original, "read-only task")
    editor.isEditable = true
    editor.setSelectedRange(NSRange(location: 2, length: 0))
    editor.setMarkedText(
      "字\n", selectedRange: NSRange(location: 2, length: 0),
      replacementRange: NSRange(location: NSNotFound, length: 0))
    let composed = editor.string
    let mark = editor.markedRange()
    until("task follows marked text") {
      editor.tasks.count == 3
        && editor.tasks[1].prefix.location == (composed as NSString).range(of: "- [X]").location
        && boxes().count == 3
    }
    check(
      editor.hasMarkedText() && editor.markedRange() == mark, "composition ended before the press")
    check(boxes()[1].isEnabled, "checkbox stayed disabled")
    press(boxes()[1])
    check(
      editor.string == composed.replacingOccurrences(of: "[X]", with: "[ ]")
        && editor.hasMarkedText() && editor.markedRange() == mark,
      "press on \(composed.debugDescription) made \(editor.string.debugDescription), mark \(mark) became \(editor.markedRange())"
    )
    editor.setMarkedText(
      "文字", selectedRange: NSRange(location: 2, length: 0), replacementRange: mark)
    check(editor.markedRange() == NSRange(location: mark.location, length: 2), "lost candidate")
  }
}
