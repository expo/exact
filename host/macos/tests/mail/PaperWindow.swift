extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker,
      let registry = windowRegistryStorage as? MacWindowRegistry
    else { fatalError("missing windows") }
    let other = registry.openAuxiliaryWindow(
      planData: planData, url: "/", title: "", size: NSSize(width: 720, height: 510),
      targetId: "exact:window:other", reuse: false, epoch: exact_app_auth_epoch(appHandle))
    defer { other.close() }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline {
          fatalError(
            "\(label) \(window.title) \(host.testIds.values) \(String(describing: window.toolbar?.items.map(\.label)))"
          )
        }
        window.layoutIfNeeded()
        other.layoutIfNeeded()
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func press(_ name: String) { precondition(host.performAccessiblePress(find(name)!)) }
    until("Library") {
      find("open") != nil && other.sessionView?.testIds.values.contains("open") == true
    }
    let originalTitle = window.title
    let transparent = window.titlebarAppearsTransparent
    let original = window.backgroundColor
    let separator = window.titlebarSeparatorStyle
    let otherTransparency = other.titlebarAppearsTransparent
    let otherSeparator = other.titlebarSeparatorStyle
    let second = other.backgroundColor
    press("open")
    until("Book") { find("scroll") != nil && window.toolbar?.items.last?.label == "Save" }
    let toolbar = window.toolbar!
    let band = window.frame.height - window.contentLayoutRect.maxY
    func checkPaper() {
      precondition(window.title == "Book" && window.toolbar === toolbar && toolbar.isVisible)
      precondition(toolbar.items.map(\.label) == ["Back", "Save"])
      precondition(
        window.titlebarAppearsTransparent && window.titlebarSeparatorStyle == .none,
        "opaque toolbar")
      for (name, rgba) in [(NSAppearance.Name.aqua, UInt32(0xfff2_d0ff)), (.darkAqua, 0x221f_18ff)]
      {
        NSAppearance(named: name)!.performAsCurrentDrawingAppearance {
          precondition(macCGColorMatchesRGBA(window.backgroundColor.cgColor, rgba), "paper colour")
        }
      }
      precondition(
        other.backgroundColor == second && other.titlebarAppearsTransparent == otherTransparency
          && other.titlebarSeparatorStyle == otherSeparator)
      precondition(window.frame.height - window.contentLayoutRect.maxY == band)
    }
    checkPaper()
    let scroll = host.views[find("scroll")!] as! NSScrollView
    scroll.contentView.scroll(to: NSPoint(x: 0, y: 200))
    scroll.reflectScrolledClipView(scroll.contentView)
    precondition(scroll.contentView.bounds.minY > 0)
    checkPaper()
    press("notes")
    until("Notes") {
      host.routeSheets.front?.sheetParent === window && !host.routeSheets.transitioning
    }
    checkPaper()
    press("close")
    until("dismiss") { host.routeSheets.front == nil && !host.routeSheets.transitioning }
    checkPaper()
    let save = toolbar.items.last!
    precondition(save.isEnabled && NSApp.sendAction(save.action!, to: save.target, from: save))
    until("Save") { window.toolbar?.items.last?.isEnabled == false }
    checkPaper()
    precondition(host.performNavigationBack())
    until("Back") { window.toolbar == nil && find("open") != nil }
    precondition(
      window.backgroundColor == original && window.title == originalTitle
        && window.titlebarAppearsTransparent == transparent
        && window.titlebarSeparatorStyle == separator)
  }
}
