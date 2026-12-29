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
    for offset in [18, 14, 0] {
      guard font(11).isItalic, font(14).isItalic, font(14).isBold,
        font(14).pointSize == base.pointSize
      else { fatalError("comment face") }
      area.setSelectedRange(NSRange(location: offset, length: 0))
      area.insertText("x", replacementRange: area.selectedRange())
      until { host.snapshot?.text(area.nodeId) == area.string }
      precondition(area.selectedRange().location == offset + 1)
      if offset == 18 { precondition(font(18) == base) }
      area.undo(nil)
      until { host.snapshot?.text(area.nodeId) == original }
      precondition(area.string == original && area.selectedRange().location == offset)
    }
  }
}

extension NSFont {
  fileprivate var isItalic: Bool { fontDescriptor.symbolicTraits.contains(.italic) }
  fileprivate var isBold: Bool { fontDescriptor.symbolicTraits.contains(.bold) }
}
