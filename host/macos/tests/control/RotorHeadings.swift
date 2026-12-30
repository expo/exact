extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let host = sessionView else { fatalError("missing session") }
    let deadline = Date().addingTimeInterval(8)
    while !host.testIds.values.contains("Beta"), Date() < deadline {
      _ = RunLoop.main.run(mode: .default, before: deadline)
    }
    func view(_ name: String) -> NSView? {
      host.views[host.testIds.first { $0.value == name }!.key]
    }
    precondition(view("Alpha") == nil, "heading already mounted")
    let rotor = view("list")!.accessibilityCustomRotors()[0]
    func search(_ filter: String) -> AnyObject? {
      let query = NSAccessibilityCustomRotor.SearchParameters()
      query.searchDirection = .next
      query.filterString = filter
      return rotor.itemSearchDelegate?.rotor(rotor, resultFor: query)?.targetElement
    }
    let first = search("")
    precondition(first != nil && first === view("Alpha"), "mount on first search")
    let beta = view("Beta")!
    precondition(beta.accessibilityTitle() == "Beta")
    precondition(search("eTA") === beta, "filter by title")
    precondition(search("neither") == nil)
  }
}
