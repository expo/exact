extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func until(_ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > limit { fatalError("editor did not settle") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func source() -> SceneTextAreaView? {
      host.views.values.compactMap { ($0 as? SceneTextAreaScroll)?.textArea }.first
    }
    until { source() != nil }
    let area = source()!
    precondition(window.makeFirstResponder(area))
    let original = area.string
    func font(_ i: Int) -> NSFont {
      area.textStorage!.attribute(.font, at: i, effectiveRange: nil) as! NSFont
    }
    let base = font(0)
    let layout = area.textLayoutManager!
    layout.ensureLayout(for: layout.documentRange)
    let origin = layout.documentRange.location
    let paragraph = layout.textLayoutFragment(for: origin)!
    applyFieldFonts(area.textStorage!, base, [])
    precondition(font(11) == base && font(17) == base)
    paintMacField(area, area)
    precondition(paragraph === layout.textLayoutFragment(for: origin))
    func chips() -> [CALayer] {
      window.display()
      return (area.layer?.sublayers ?? []).flatMap { $0.sublayers ?? [] }
        .filter {
          $0.backgroundColor
            == packedNSColor(host.isDarkAppearance ? 0x2233_44ff : 0xffdd_88ff).cgColor
        }
    }
    let wide = chips().map(\.cornerRadius)
    let container = area.textContainer!
    let size = container.size
    container.widthTracksTextView = false
    container.size.width = base.pointSize * 3
    area.needsLayout = true
    let wrapped = chips()
    guard wide.count == 1, wide.first == 6, wrapped.count >= 2,
      Set(wrapped.map { $0.frame.minY }).count == wrapped.count,
      wrapped.allSatisfy({ $0.cornerRadius > 0 })
    else { fatalError("rounded lines \(wide.count) then \(wrapped.map { $0.frame })") }
    container.size = size
    container.widthTracksTextView = true
    area.needsLayout = true
    precondition(chips().count == 1 && area.typingAttributes[.backgroundColor] == nil)
    precondition(area.textStorage!.attribute(.backgroundColor, at: 11, effectiveRange: nil) == nil)
    for offset in [18, 14, 0] {
      guard font(11).fontName == "Exeter-Italic", font(14).fontName == "Exeter-BoldItalic",
        font(14).pointSize == base.pointSize
      else { fatalError("comment face") }
      area.setSelectedRange(NSRange(location: offset, length: 0))
      // Hold the edit locally until we have inspected the inserted character.
      if offset == 18 { area.changeOnly = true }
      area.insertText("x", replacementRange: area.selectedRange())
      if offset == 18 {
        precondition(chips().isEmpty)
        precondition(host.snapshot?.text(area.nodeId) == original && font(18) == base)
        area.changeOnly = false
        area.publishEdit()
      }
      until { host.snapshot?.text(area.nodeId) == area.string }
      precondition(area.selectedRange().location == offset + 1)
      if offset == 18 { precondition(font(18) == base) }
      area.undo(nil)
      until { host.snapshot?.text(area.nodeId) == original }
      precondition(area.string == original && area.selectedRange().location == offset)
    }
    area.setMarkedText(
      "あい", selectedRange: NSRange(location: 2, length: 0),
      replacementRange: NSRange(location: 11, length: 2))
    precondition(area.hasMarkedText())
    paintMacField(area, area)
    area.unmarkText()
    until { host.snapshot?.text(area.nodeId) == "let x = 1;\nあい note" }
    until { FieldPaintCompletion.observer(area) == nil }
    precondition(font(14) == base && font(17) == base)
  }
}
