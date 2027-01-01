extension ExactMacAppDelegate {
  /// A text gets a view from what asks for one. A reader then hears what the page says.
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    NSApp.finishLaunching()
    guard let window, let host = sessionView else { fatalError("no window") }
    func check(_ ok: Bool, _ what: String) { if !ok { fatalError(what) } }
    func node(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func text(_ name: String) -> MacGlyphTextView? { host.views[node(name)] as? MacGlyphTextView }
    func press(_ name: String, _ type: NSEvent.EventType = .leftMouseDown, _ dx: CGFloat = 2) {
      let place = host.placement(node(name), in: host.snapshot!)
      let at = CGPoint(x: place.frame.minX + dx, y: place.frame.midY)
      let event = NSEvent.mouseEvent(
        with: type, location: place.parent.convert(at, to: nil), modifierFlags: [], timestamp: 0,
        windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
      _ = host.monitorInput(event)
      let hit = host.contentHit(at: event.locationInWindow)
      if type == .leftMouseDown {
        hit?.mouseDown(with: event)
      } else {
        hit?.mouseDragged(with: event)
      }
    }
    let deadline = Date().addingTimeInterval(15)
    while host.testIds.count < 12, Date() < deadline {
      _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
    }
    let names = ["title", "note", "mixed", "tabbed", "row", "caption"]
    for name in names { check(text(name) == nil, "\(name) at launch") }

    press("caption")
    check(text("caption") == nil, "a control's text took its press")
    press("note")
    check(text("note") != nil && text("title") == nil, "the pressed text")
    press("note", .leftMouseDragged, 60)
    let note = text("note")!
    check(note.selectedRange?.isEmpty == false, "no selection")
    note.updateLayer()
    check(note.layer?.contents != nil, "the selection does not show")
    let run = note.decodedLines[0].runs[0]
    let font = Unmanaged<CTFont>.fromOpaque(note.font(run.faceIndex, run.sizeBits)!)
    var (letters, glyphs) = (Array("A note".utf16), [CGGlyph](repeating: 0, count: 6))
    CTFontGetGlyphsForCharacters(font.takeUnretainedValue(), &letters, &glyphs, 6)
    check(run.glyphs.starts(with: glyphs), "the selection shows other letters")
    note.clearSelection()
    note.updateLayer()
    check(note.layer?.contents == nil, "the selection stayed")

    // A paragraph with a link has views once the pointer reaches it.
    func flip(_ title: String) {
      check(host.performAccessiblePress(node("flip")), "no press")
      while host.snapshot?.text(node("title")) != title, Date() < deadline {
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    check(host.views[node("bold")] == nil, "a span at launch")
    // A box in a list has a view only for more than its colours and borders.
    check(host.views[node("card")] == nil, "a painted box")
    check(host.views[node("faded")] != nil, "a box with an opacity")
    // An image without a view has the size of its picture, and of the next one.
    func waitForPhoto(_ width: Float) {
      while host.snapshot?.node(node("photo"))?.width != width, Date() < deadline {
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
      let shown = host.snapshot?.node(node("photo"))?.width
      check(shown == width, "an image \(shown ?? 0) points wide, not \(width)")
      check(host.views[node("photo")] == nil, "an image in a list")
    }
    waitForPhoto(6)
    flip("New title")
    waitForPhoto(9)
    // With as many tables as this page has, the bit of dashed borders also stands for a fade.
    check(SceneTable.borderpattern.rawValue == 63, "the page has too few tables")
    check(host.views[node("fading")] != nil, "an image that fades in")
    // Its view has the picture at once, also when the cache has let go of it.
    macWindowImages(host).loader.trimForPressure(.critical)
    let copied = mountedMacView(host, node("photo")) as? SceneImageView
    check(copied?.hasPicture == true, "an asked image without its picture")
    check(text("mixed") == nil && host.views[node("link")] == nil, "a link at launch")
    let title = host.placement(node("title"), in: host.snapshot!)
    let line = host.placement(node("mixed"), in: host.snapshot!)
    func point(_ place: MacPlacement) {
      let at = NSPoint(x: place.frame.minX + 2, y: place.frame.midY)
      host.updatePointerTarget(windowPoint: place.parent.convert(at, to: nil))
    }
    point(title)
    check(text("mixed") == nil, "the pointer was elsewhere")
    point(line)
    check(host.views[node("link")]?.isDescendant(of: text("mixed")!) == true, "a pointed link")
    flip("Title")
    // After the first Tab, a paragraph has views while it has a link.
    host.rebuildKeyViewLoopIfNeeded()
    check(text("tabbed") == nil, "a paragraph without links after Tab")
    flip("New title")
    check(host.views[node("tab")]?.isDescendant(of: text("tabbed")!) == true, "a link after Tab")
    check(host.views[node("reached")] != nil, "the words beside a link after Tab")
    flip("Title")
    check(text("tabbed") == nil, "a paragraph that lost its link")

    // A press on a span gives views to the whole paragraph.
    press("mixed", .leftMouseDown, 90)
    check(host.views[node("bold")] != nil, "a span of the pressed text")
    press("mixed", .leftMouseDragged, 10)
    check(text("mixed")?.selectedRange?.isEmpty == false, "no selection over spans")
    text("mixed")!.clearSelection()

    let scroll = host.views[node("list")] as! SceneScrollView
    scroll.revealPosition(CGPoint(x: 0, y: 40))
    // As assistive technology asks: through the system, which answers its own process on the
    // thread that asks.
    window.orderBack(nil)
    var said: [String] = []
    func value(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
      var value: CFTypeRef?
      AXUIElementCopyAttributeValue(element, name as CFString, &value)
      return value
    }
    func read(_ element: AXUIElement) {
      let words = ["AXValue", "AXDescription", "AXTitle"].lazy.compactMap {
        value(element, $0) as? String
      }
      if let first = words.first(where: { !$0.isEmpty }) { said.append(first) }
      for child in value(element, "AXChildren") as? [AXUIElement] ?? [] { read(child) }
    }
    let app = AXUIElementCreateApplication(getpid())
    for window in value(app, "AXWindows") as? [AXUIElement] ?? [] {
      // The system then answers with the application itself, which has no end of children.
      if CFEqual(window, app) { fatalError("a reader needs a Mac whose screen is not locked") }
      read(window)
    }
    let page = ["Texts", "Title", "A note to select", "Plain and bold and ", "Reached by ", "Flip"]
    let spans = ["Plain and", "bold", "and", "Reached by"]
    let whole = said.filter { !spans.contains($0) }
    check(whole.starts(with: page + ["Row 0", "Photo", "Row 1", "Row 2", "Row 3"]), "\(said)")
    for name in names { check(text(name) != nil, "\(name) for a reader") }
    let photo = host.views[node("photo")] as? SceneImageView
    check(photo?.hasPicture == true && photo?.superview != nil, "an image for a reader")
    check(scroll.contentView.scrollPosition.y == 40, "the reader scrolled the page")

    // What comes later has its view at once.
    flip("New title")
    check(text("later")?.sourceText == "Later", "a new text has no view")
    window.orderOut(nil)
  }
}
