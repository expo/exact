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
    let dialogs = MacDialogHost(background: false)
    dialogs.host = host
    host.dialogHostStorage = dialogs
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
    func search(
      _ from: String?, _ next: Bool = true, using current: NSAccessibilityCustomRotor? = nil
    ) -> AnyObject? {
      let rotor = current ?? rotor
      let query = NSAccessibilityCustomRotor.SearchParameters()
      query.searchDirection = next ? .next : .previous
      if let from { query.currentItem = .init(targetElement: element(from)) }
      return rotor.itemSearchDelegate?.rotor(rotor, resultFor: query)?.targetElement
    }
    let groups = view("First").enclosingScrollView!.accessibilityCustomRotors()[0]
    precondition(search(nil, using: groups) === element("First"), "first in group")
    precondition(search("FirstMore", using: groups) === element("Last"), "next group")
    precondition(search("mark") === element("A"), "outside next")
    precondition(search("mark", false) === element("C"), "outside previous")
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
    precondition(view("open").accessibilityPerformPress())
    until("cover") { dialogs.modal != nil && view("done").window?.sheetParent === window }
    precondition(list.accessibilityCustomRotors().isEmpty, "covered offer")
    precondition(search(nil) == nil, "covered search")
    precondition(view("done").accessibilityPerformPress())
    until("dismissal") { dialogs.modal == nil && window.attachedSheet == nil }
    precondition(search(nil) === element("A"))
    precondition(view("hold").accessibilityPerformPress())
    until("inert list") { list.accessibilityCustomRotors().isEmpty }
    precondition(search(nil) == nil)
    precondition(view("hold").accessibilityPerformPress())
    until("active") { search(nil) === element("A") }
    precondition(view("toggle").accessibilityPerformPress())
    until("removed") { !host.testIds.values.contains("A") }
    precondition(view("toggle").accessibilityPerformPress())
    until("replacement") { host.testIds.values.contains("A") }
    let newList = view("A").enclosingScrollView!
    let replacement = newList.accessibilityCustomRotors()[0]
    precondition(search(nil) == nil, "replaced")
    precondition(search(nil, using: replacement) === element("A"))
    host.retireWindow()
    precondition(newList.accessibilityCustomRotors().isEmpty, "retired offer")
    precondition(search(nil, using: replacement) == nil, "retired search")
    window.orderOut(nil)
  }
}
