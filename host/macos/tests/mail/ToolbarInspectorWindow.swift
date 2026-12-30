extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing window or wrong owner")
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ step: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(step), \(host.testIds)") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    window.setContentSize(NSSize(width: 960, height: 640))
    window.becomeKey()
    until("inbox") {
      find("disclosure") != nil && window.toolbar?.items.last is NSSearchToolbarItem
    }
    window.layoutIfNeeded()
    guard let bar = window.toolbar, bar.allowsUserCustomization,
      let owner = bar.delegate as? MacToolbarHost,
      let search = bar.items.last as? NSSearchToolbarItem,
      let disclosure = host.views[find("disclosure")!] as? SceneControlView,
      let view = NSApp.mainMenu?.items.first(where: { $0.identifier?.rawValue == "View" })?.submenu,
      let menu = view.item(withTitle: "Show Inspector")
    else { fatalError("missing inspector controls") }

    let field = search.searchField
    guard window.makeFirstResponder(field), let editor = field.currentEditor() as? NSTextView else {
      fatalError("no search editor")
    }
    editor.insertText("inbox", replacementRange: editor.selectedRange())
    until("query") { find("query").flatMap { host.snapshot?.text($0) } == "inbox" }
    let caret = NSRange(location: 2, length: 0)
    editor.setSelectedRange(caret)
    bar.runCustomizationPalette(nil)
    let defaults = owner.toolbarDefaultItemIdentifiers(bar)
    guard !window.isVisible, bar.customizationPaletteIsRunning,
      !owner.toolbarAllowedItemIdentifiers(bar).contains(search.itemIdentifier),
      defaults.contains(search.itemIdentifier),
      let preview = owner.toolbar(
        bar, itemForItemIdentifier: search.itemIdentifier, willBeInsertedIntoToolbar: false),
      preview !== search
    else { fatalError("missing palette or separate search preview in the default set") }
    bar.removeItem(at: 0)
    bar.displayMode = .iconAndLabel
    until("hidden Clear") { owner.savedToolbar.items.count == 1 }
    if #available(macOS 15, *) {
      bar.itemIdentifiers = defaults
      until("default set") { owner.savedToolbar.items.count == 2 && bar.items.last === search }
    }
    func done(_ view: NSView) -> NSButton? {
      if let button = view as? NSButton, button.title == "Done" { return button }
      for child in view.subviews {
        if let button = done(child) { return button }
      }
      return nil
    }
    guard
      let finish = NSApp.windows.filter({ $0 !== window }).compactMap({
        $0.contentView.flatMap(done)
      }).first
    else { fatalError("missing Done in Customize Toolbar") }
    finish.performClick(nil)
    until("palette closed") { !bar.customizationPaletteIsRunning }
    guard field.currentEditor() === editor, editor === window.firstResponder,
      editor.string == "inbox", editor.selectedRange() == caret
    else {
      fatalError(
        "lost the editor during customization, \(field.stringValue), \(editor.selectedRange())")
    }

    let inspector = NSToolbarItem.Identifier("exact.command.inspector")
    func check(_ shown: Bool) {
      until("inspector \(shown)") { (find("details") != nil) == shown }
      let state: NSControl.StateValue = shown ? .on : .off
      guard !window.isVisible, menu.isEnabled, menu.state == state,
        disclosure.isAccessibilityExpanded() == shown,
        disclosure.subviews.compactMap({ $0 as? NSButton }).first?.state == state,
        let item = bar.items.first(where: { $0.itemIdentifier == inspector }),
        item.label == menu.title, (item.view as? NSButton)?.state == state,
        item.menuFormRepresentation?.state == state
      else { fatalError("inspector \(shown), menu \(menu), toolbar \(bar.items.map(\.label))") }
    }
    check(false)
    view.performActionForItem(at: view.index(of: menu))
    check(true)
    let index = bar.items.firstIndex { $0.itemIdentifier == inspector }!
    (bar.items[index].view as! NSButton).performClick(nil)
    check(false)
    precondition(disclosure.accessibilityPerformPress())
    check(true)
    bar.removeItem(at: index)
    until("removed inspector") {
      !owner.savedToolbar.items.contains { $0.itemIdentifier == inspector }
    }
    view.performActionForItem(at: view.index(of: menu))
    until("hidden inspector") { find("details") == nil }
    bar.insertItem(withItemIdentifier: inspector, at: 0)
    until("restored inspector") { owner.savedToolbar.items.first?.itemIdentifier == inspector }
    check(false)
  }
}
