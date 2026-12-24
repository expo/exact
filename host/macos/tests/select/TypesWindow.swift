extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let host = sessionView, let id = host.nodeByTestId("types"),
      let log = host.nodeByTestId("log"), let control = host.views[id] as? SceneSelectView
    else { fatalError("missing note types") }
    let popup = control.popup
    func press(_ name: String) {
      let scene = host.snapshot!
      precondition(host.performAccessiblePress(scene.order.first { scene.name($0) == name }!))
    }
    func check(_ step: String, _ titles: [String], _ title: String?, _ state: String) {
      let text = host.snapshot!.text(log)
      guard popup.itemTitles == titles, popup.titleOfSelectedItem == title, text == state else {
        let shown = popup.titleOfSelectedItem ?? "nothing"
        FileHandle.standardError.write(
          Data("\(step): \(popup.itemTitles) shows \(shown), \(text)\n".utf8))
        exit(1)
      }
    }
    // AppKit closes the menu, then sends its choice.
    func choose(_ row: Int, after change: String) {
      control.menuWillOpen(popup.menu!)
      press(change)
      control.menuDidClose(popup.menu!)
      popup.selectItem(at: row)
      precondition(popup.sendAction(popup.action, to: popup.target))
    }
    func settle() { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05)) }

    check("opened", ["Basic", "Cloze"], "Basic", "Basic 0")
    choose(1, after: "Install")
    check("a moved choice", ["Basic", "Cloze"], "Cloze", "Cloze 1")
    settle()
    check("after the menu", ["Cloze", "Listening", "Basic"], "Cloze", "Cloze 1")
    choose(0, after: "Remove")
    settle()
    check("a removed choice", ["Listening", "Basic"], nil, "Cloze 1")
    press("Install")
    check("a returned choice", ["Cloze", "Listening", "Basic"], "Cloze", "Cloze 1")
    press("Expect")
    check("a choice to come", ["Cloze", "Listening", "Basic"], nil, "Reading 1")
    press("Arrive")
    check("its arrival", ["Listening", "Reading"], "Reading", "Reading 1")
  }
}
