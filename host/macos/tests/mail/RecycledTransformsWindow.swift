extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func view(_ name: String) -> NSView? {
      host.testIds.first { $0.value == name }.flatMap { host.views[$0.key] }
    }
    func text(_ name: String) -> String? {
      host.testIds.first { $0.value == name }.flatMap { host.snapshot?.text($0.key) }
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("\(label): \(text("page") ?? "-")") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02))
      }
      window.displayIfNeeded()
    }
    func check(_ ok: Bool, _ label: @autoclosure () -> String) {
      if !ok { fatalError(label()) }
    }
    window.alphaValue = 0
    window.orderFront(nil)
    // The left and right edges of the bar as the layers draw them.
    func drawn() -> [CGFloat] {
      guard let layer = view("bar")?.layer, let page = window.contentView?.layer
      else { fatalError("no bar") }
      let bar = layer.convert(layer.bounds, to: page)
      return [bar.minX.rounded(), bar.maxX.rounded()]
    }
    until("the start") { view("bar") != nil }
    let full = drawn()
    for (page, edges) in [
      ("1", [full[0], full[0] + 80]), ("2", [full[0], full[0] + 80]), ("3", full),
    ] {
      let (old, reused) = (view("bar"), host.recycledViewCount)
      view("next")?.accessibilityPerformPress()
      until("page \(page)") { text("page") == "Page \(page)" }
      if page != "1" {
        check(host.recycledViewCount > reused && view("bar") === old, "page \(page): another view")
      }
      check(drawn() == edges, "page \(page): \(drawn()), not \(edges)")
    }
    window.orderOut(nil)
  }
}
