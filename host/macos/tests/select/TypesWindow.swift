extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let host = sessionView, let id = host.nodeByTestId("types"),
      let log = host.nodeByTestId("log"), let control = host.views[id] as? SceneSelectView
    else { fatalError("missing note types") }
    let popup = control.popup
    let menu = popup.menu!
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
    // AppKit tells the menu's delegate that it closed, then sends the choice.
    func open() { menu.delegate!.menuWillOpen!(menu) }
    func close(choosing row: Int) {
      menu.delegate!.menuDidClose!(menu)
      popup.selectItem(at: row)
      precondition(popup.sendAction(popup.action, to: popup.target))
    }
    func settle() { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05)) }

    let two = ["Basic", "Cloze"]
    let three = ["Cloze", "Listening", "Basic"]
    check("opened", two, "Basic", "Basic 0")
    open()
    press("Install")
    precondition(!control.selectValueFromScript("Cloze"))
    close(choosing: 1)
    check("a moved choice", two, "Cloze", "Cloze 1")
    open()
    settle()
    check("a menu opened again at once", two, "Cloze", "Cloze 1")
    close(choosing: 1)
    settle()
    check("after the menu", three, "Cloze", "Cloze 2")
    open()
    press("Remove")
    close(choosing: 0)
    settle()
    check("a removed choice", ["Listening", "Basic"], nil, "Cloze 2")
    press("Install")
    check("a returned choice", three, "Cloze", "Cloze 2")
    open()
    press("Lock")
    close(choosing: 2)
    settle()
    check("a disabled choice", three, "Cloze", "Cloze 2")
    press("Expect")
    check("a choice to come", three, nil, "Reading 2")
    press("Arrive")
    check("its arrival", ["Listening", "Reading"], "Reading", "Reading 2")
    open()
    press("Hide")
    close(choosing: 0)
    settle()
    guard host.nodeByTestId("other") != nil, host.snapshot!.text(log) == "Reading 2" else {
      fatalError("a control that has gone sent its choice")
    }
  }
}
