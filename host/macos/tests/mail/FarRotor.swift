extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("missing \(label)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func view(_ name: String) -> NSView {
      guard let id = host.testIds.first(where: { $0.value == name })?.key,
        let view = host.views[id]
      else { fatalError("missing \(name)") }
      return view
    }
    until("first window") { host.testIds.values.contains("B") }
    precondition(!host.testIds.values.contains("C"))
    let list = view("B").enclosingScrollView!
    precondition(list.accessibilityCustomRotors().count == 1, "missing virtualized rotor")
    let rotor = list.accessibilityCustomRotors()[0]
    precondition(rotor.label == "Missed answers")
    func element(_ name: String) -> NSAccessibilityElementProtocol {
      NSAccessibility.unignoredDescendant(of: macFocusTargetView(view(name)))
        as! NSAccessibilityElementProtocol
    }
    func search(
      _ from: String?, _ next: Bool = true, using current: NSAccessibilityCustomRotor? = nil
    ) -> AnyObject? {
      let rotor = current ?? rotor
      let query = NSAccessibilityCustomRotor.SearchParameters()
      query.searchDirection = next ? .next : .previous
      if let from { query.currentItem = .init(targetElement: element(from)) }
      return rotor.itemSearchDelegate?.rotor(rotor, resultFor: query)?.targetElement
    }
    precondition(search("B") === element("C"), "skip hidden row")
    precondition(!host.testIds.values.contains("B"))
    let origin = list.contentView.scrollPosition
    precondition(search("C") == nil)
    until("restored") {
      list.contentView.scrollPosition == origin && host.testIds.values.contains("C")
    }
    precondition(search("C", false) === element("B"))
    for change in ["move", "remove"] {
      precondition(view(change).accessibilityPerformPress())
      until(change) { view("edit").accessibilityValue() as? String == change }
      precondition(search("B") == nil, change)
      precondition(search(nil) === element("A"))
    }
    until("deleted without selection") {
      view("count").accessibilityValue() as? String == "Presses 0 picked none count 1999"
    }
    let observer = NotificationCenter.default.addObserver(
      forName: NSView.boundsDidChangeNotification, object: list.contentView, queue: nil
    ) { _ in
      MainActor.assumeIsolated {
        let other = view("X").enclosingScrollView!.accessibilityCustomRotors()[0]
        precondition(search(nil, using: other) === element("X"))
      }
    }
    defer { NotificationCenter.default.removeObserver(observer) }
    precondition(search(nil, false) == nil, "superseded search")
    window.orderOut(nil)
  }
}
