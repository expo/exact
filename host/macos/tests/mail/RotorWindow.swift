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
    until("rows") { host.testIds.values.contains("D") }
    precondition(host.testIds.values.contains("1499") && host.testIds.values.contains("1501"))
    let list = view("A").enclosingScrollView!
    precondition(list.accessibilityCustomRotors().isEmpty)
    precondition(view("mark").accessibilityPerformPress())
    until("rotor") { !list.accessibilityCustomRotors().isEmpty }
    let rotor = list.accessibilityCustomRotors()[0]
    precondition(rotor.label == "Missed answers")
    func element(_ name: String) -> NSAccessibilityElementProtocol {
      NSAccessibility.unignoredDescendant(of: macFocusTargetView(view(name)))
        as! NSAccessibilityElementProtocol
    }
    func search(_ from: String?, _ next: Bool = true) -> AnyObject? {
      let query = NSAccessibilityCustomRotor.SearchParameters()
      query.searchDirection = next ? .next : .previous
      if let from { query.currentItem = .init(targetElement: element(from)) }
      return rotor.itemSearchDelegate?.rotor(rotor, resultFor: query)?.targetElement
    }
    precondition(search(nil) === element("A"))
    precondition(search(nil, false) === element("C"))
    precondition(search("A") === element("B"))
    precondition(search("B") === element("C"))
    precondition(search("C", false) === element("B"))
    precondition(search("A", false) == nil)
    precondition(view("update").accessibilityPerformPress())
    until("new order") { search("A") === element("C") }
    precondition(search("C", false) === element("A"))
    precondition(search("C") == nil)
    for key in ["A", "B", "C", "D"] {
      precondition((element(key) as? NSAccessibilityProtocol)?.accessibilityRole() == .button)
    }
    precondition(view("count").accessibilityValue() as? String == "Presses 0")
    precondition(view("hold").accessibilityPerformPress())
    until("inert list") { list.accessibilityCustomRotors().isEmpty }
    precondition(search(nil) == nil)
    window.orderOut(nil)
  }
}
