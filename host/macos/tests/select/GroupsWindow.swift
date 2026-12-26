extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    func until(_ step: String, _ ready: () -> Bool) {
      let limit = Date(timeIntervalSinceNow: 10)
      while !ready() {
        if Date() > limit { fatalError("waiting for \(step)") }
        _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.01))
      }
    }
    until("the window") { sessionView?.snapshot != nil && macEditsSettled(sessionView!) }
    guard let host = sessionView, let id = host.nodeByTestId("types"),
      let log = host.nodeByTestId("log"), let control = host.views[id] as? SceneSelectView
    else { fatalError("missing note types") }
    let popup = control.popup
    func press(_ name: String) {
      let scene = host.snapshot!
      precondition(host.performAccessiblePress(scene.order.first { scene.name($0) == name }!))
    }
    func choose(_ row: Int) {
      popup.selectItem(at: row)
      precondition(popup.sendAction(popup.action, to: popup.target))
    }
    func expect(_ step: String, _ titles: [String], _ selected: Int, _ state: String) {
      until(step) {
        host.snapshot!.text(log) == state && popup.itemTitles == titles
          && popup.indexOfSelectedItem == selected
      }
    }

    let opened = ["Installed", "Basic", "Cloze", "", "Any", "Suggested", "Listening", "Listening"]
    expect("a value that matches nothing", opened, -1, "nothing 0")
    precondition(popup.titleOfSelectedItem == nil, "a heading shows in the closed control")
    let items = popup.itemArray
    precondition(items[3].isSeparatorItem && !items[0].isEnabled && !items[5].isEnabled)
    if #available(macOS 14, *) {
      precondition(items[0].isSectionHeader && items[5].isSectionHeader)
    }
    if #available(macOS 14.4, *) {
      precondition(items[1].subtitle == nil && items[7].subtitle == "A transcript on the front")
    }
    let names = items[6...].map { $0.accessibilityLabel() ?? "" }
    precondition(names[1] == "Listening, A transcript on the front", "\(names)")
    precondition(names[0] != names[1])

    choose(6)
    expect("the first option of the second group", opened, 6, "listening 1")
    precondition(popup.titleOfSelectedItem == "Listening")
    let width = popup.intrinsicContentSize.width
    precondition(
      abs(control.frame.width - width) < 12, "\(control.frame.width) points for \(width)")
    choose(7)
    expect("an option with the same title", opened, 7, "reading 2")

    press("Add")
    let added = ["Yours", "Basic", "Cloze", "Image"] + opened[3...]
    expect("a new heading and option", added, 8, "reading 2")
    choose(3)
    expect("the new option", added, 3, "Image 3")
    press("Empty")
    expect("a group without options", Array(opened[4...]), -1, "Image 3")

    press("Turn")
    until("a disabled group") { !popup.itemArray[2].isEnabled }
    choose(2)
    precondition(!host.selectPicks.contains(id), "a disabled group sent a choice")
    press("Turn")
    until("an enabled group") { popup.itemArray[2].isEnabled }
    choose(2)
    expect("its option", Array(opened[4...]), 2, "listening 4")
  }
}
