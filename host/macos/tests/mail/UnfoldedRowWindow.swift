extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    func view(_ name: String) -> NSView? {
      host.testIds.first { $0.value == name }.flatMap { host.views[$0.key] }
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        window.displayIfNeeded()
        if Date() > deadline { fatalError("\(label): \(host.testIds.values.sorted())") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
    }
    func check(_ ok: Bool, _ label: @autoclosure () -> String) {
      if !ok { fatalError(label()) }
    }
    window.alphaValue = 0
    window.orderFront(nil)
    until("the list") { view("row-0") != nil }
    guard let scroll = view("items") as? NSScrollView else { fatalError("no list") }
    // The row's distance from the top of the list as the person sees it.
    func top() -> CGFloat? {
      view("row-12").map {
        $0.convert($0.bounds, to: scroll.contentView).minY - scroll.contentView.bounds.minY
      }
    }
    scroll.contentView.scroll(to: NSPoint(x: 0, y: 1_100))
    scroll.reflectScrolledClipView(scroll.contentView)
    until("row 12") { top() == 52 && host.scrollReports.postedCount > 0 }
    func act(_ button: String, _ shown: String) {
      view(button)?.accessibilityPerformPress()
      until(shown) { view(shown) != nil }
      check(top() == 52, "\(button) moved row 12 from 52 to \(String(describing: top()))")
    }
    act("toggle", "row-a")
    view("toggle")?.accessibilityPerformPress()
    until("the folded row") { view("row-a") == nil }
    check(top() == 52, "folding moved row 12 to \(String(describing: top()))")
    let before = scroll.contentView.bounds.minY
    view("page")?.accessibilityPerformPress()
    until("the page") { scroll.contentView.bounds.minY == before + 480 }
    check(top() == 52, "a page in front moved row 12 to \(String(describing: top()))")
    window.orderOut(nil)
  }
}
