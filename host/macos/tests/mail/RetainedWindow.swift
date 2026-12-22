extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong engine placement")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func view(_ name: String) -> NSView? { id(name).flatMap { host.views[$0] } }
    func wait(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        if Date() >= deadline { fatalError(label) }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func resize(_ width: CGFloat) {
      window.setContentSize(NSSize(width: width, height: 520))
    }
    resize(640)
    wait("home") { view("open")?.window === window && host.bounds.width == 640 }
    precondition(host.performAccessiblePress(id("open")!))
    wait("covered list") {
      host.snapshot?.entries.map(\.column) == [0, 0] && view("row-50") != nil
    }
    let list = view("rows") as! SceneScrollView
    let row = view("row-50")!
    let clip = list.contentView
    let frame = list.frame
    let range = clip.scrollRange
    host.flushMacScrollReports()
    precondition(
      host.snapshot?.inert(list.nodeId) == true
        && host.deferredWrites[list] != nil)
    precondition(clip.scrollPosition.y == 0 && range.height == 8640)
    let before = host.scrollReports.postedCount
    resize(1000)
    wait("split") {
      host.snapshot?.entries.map(\.column) == [0, 1] && host.snapshot?.inert(list.nodeId) == false
    }
    host.flushMacScrollReports()
    precondition(view("rows") === list && view("row-50") === row)
    precondition(list.frame == frame && clip.scrollRange == range)
    guard clip.scrollPosition.y == 4500, host.deferredWrites[list] == nil,
      host.scrollReports.postedCount == before + 1, host.scrollReports.pending[list.nodeId] == nil
    else {
      fatalError(
        "split at \(clip.scrollPosition.y), deferred \(host.deferredWrites[list] != nil), reports \(host.scrollReports.postedCount - before)"
      )
    }
    precondition(row.isDescendant(of: list.flippedDoc) && !row.isHiddenOrHasHiddenAncestor)
    precondition(row.convert(row.bounds, to: list.flippedDoc).intersects(clip.documentVisibleRect))

    let filter = view("filter") as! SceneTextField
    let title = view("title") as! SceneTextField
    func edit(_ field: SceneTextField, _ text: String, _ range: NSRange) {
      precondition(window.makeFirstResponder(field))
      let editor = field.activeEditor!
      editor.insertText(text, replacementRange: editor.selectedRange())
      editor.setSelectedRange(range)
      precondition(editor.string == text && editor.selectedRange() == range)
    }
    func split(_ wide: Bool) {
      resize(wide ? 1000 : 640)
      wait("split width") {
        host.snapshot?.entries.map(\.column) == [0, wide ? 1 : 0]
          && filter.isHiddenOrHasHiddenAncestor == !wide
      }
    }
    func check(_ field: SceneTextField, _ range: NSRange) {
      guard let editor = field.activeEditor, window.firstResponder === editor else {
        fatalError("lost focus on \(field.nodeId)")
      }
      guard editor.selectedRange() == range else {
        fatalError("expected \(range), selected \(editor.selectedRange())")
      }
    }
    let blue = NSRange(4..<8)
    edit(filter, "red blue", blue)
    split(false)
    precondition(filter.activeEditor == nil)
    split(true)
    precondition(filter.stringValue == "red blue")
    check(filter, blue)

    let caret = NSRange(1..<1)
    filter.activeEditor!.setSelectedRange(caret)
    split(false)
    split(true)
    check(filter, caret)

    split(false)
    edit(title, "Note", NSRange(2..<2))
    split(true)
    check(title, NSRange(2..<2))
  }
}
