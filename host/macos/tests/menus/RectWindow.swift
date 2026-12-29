private final class FlippedPage: NSView {
  override var isFlipped: Bool { true }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let window = window!
    let host = sessionView!
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        guard Date() < deadline else { fatalError(label) }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    until("first frame") { host.firstFrameTime != nil && window.isVisible }
    let dialogs = host.dialogHostStorage as! MacDialogHost
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    func press(_ name: String) { precondition(host.performAccessiblePress(id(name))) }
    let page = id("page")
    let target = id("definition")
    let image = host.views[page]!
    let surface = window.contentView!
    func panel() -> NSPopover? { dialogs.nativePopovers.panel(target) }
    func check(_ view: NSView, x: CGFloat, width: CGFloat = 64) {
      let y = view.isFlipped ? 32 : view.bounds.height - 50
      let expected = view.convert(CGRect(x: x, y: y, width: width, height: 18), to: surface)
      until("expected \(expected), got \(String(describing: panel()?.positioningRect))") {
        panel()?.positioningRect == expected
      }
      print("Word in window", surface.convert(expected, to: nil))
    }
    func send(_ rect: CGRect, from source: UInt32) {
      let snapshot = host.snapshot!
      dialogs.applyDialogCommands([
        MacDialogCommand(
          target: target, action: 4, generation: snapshot.node(target)!.generation,
          source: source, sourceGeneration: snapshot.node(source)!.generation, sourceRect: rect)
      ])
    }
    for x in [CGFloat.nan, 610] {
      send(CGRect(x: x, y: 32, width: 64, height: 18), from: page)
    }
    send(.zero, from: page)
    precondition(panel() == nil)
    press("open")
    check(image, x: 20)
    let first = panel()!
    let draft = NSTextField(string: "draft")
    first.contentViewController!.view.addSubview(draft)
    let start = image.frame.minX
    press("resize")
    until("sidebar") { image.frame.minX == start + 60 }
    check(image, x: 20)
    let editorWindow = draft.window!
    precondition(editorWindow.makeFirstResponder(draft))
    let editor = draft.currentEditor()!
    press("next")
    check(image, x: 120)
    precondition(
      panel() === first && dialogs.presentedCount == 1 && draft.window != nil
        && draft.stringValue == "draft" && editorWindow.firstResponder === editor
        && draft.currentEditor() === editor)
    let word = CGRect(x: 20, y: 32, width: 64, height: 18)
    let sidebar = id("sidebar")
    let place = host.placement(sidebar, in: host.snapshot!)
    precondition(host.views[sidebar] == nil && place.parent.isFlipped)
    send(word, from: sidebar)
    let box = word.offsetBy(dx: place.frame.minX, dy: place.frame.minY)
    until("layout-only source") {
      panel()?.positioningRect == place.parent.convert(box, to: surface)
    }
    // The clipboard completion can dismiss only the opening that requested the hide.
    let pending = dialogs.stack.last!
    pending.hiding = true
    send(word, from: page)
    precondition(dialogs.stack.last !== pending && dialogs.stack.last?.hiding == false)
    check(image, x: 20)
    press("toggle")
    until("toggle closed") { panel() == nil }
    let clip = NSClipView(frame: CGRect(x: 120, y: 100, width: 300, height: 180))
    host.addSubview(clip)
    for view in [FlippedPage(), NSView()] {
      view.frame = CGRect(x: 0, y: 0, width: 600, height: 180)
      clip.documentView = view
      clip.scroll(to: .zero)
      clip.postsFrameChangedNotifications = false
      clip.postsBoundsChangedNotifications = false
      host.views[page] = view
      press("toggle")
      check(view, x: 20)
      clip.frame.origin.x += 10
      check(view, x: 20)
      clip.scroll(to: CGPoint(x: 52, y: 0))
      check(view, x: 52, width: 32)
      press("toggle")
      until("closed") { panel() == nil }
      precondition(!clip.postsFrameChangedNotifications && !clip.postsBoundsChangedNotifications)
    }
    host.views[page] = image
    press("open")
    check(image, x: 20)
    host.views[page] = nil
    followAppNamedBoxes(host, host.snapshot!)
    until("source removed") { panel() == nil }
  }
}
