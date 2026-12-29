extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    defer { window.orderOut(nil) }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(4)
      while !ready() {
        if Date() > deadline {
          fatalError(
            "waiting for \(label), title \(window.title), items \(window.toolbar?.items.map(\.label) ?? [])"
          )
        }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func mark() -> NSImageView? {
      window.toolbar?.items.compactMap { $0.view as? NSImageView }.first
    }
    window.setContentSize(NSSize(width: 960, height: 600))
    until("initial scene") { host.snapshot != nil }
    guard window.title == "Library" else { fatalError("initial title \(window.title)") }
    until("wordmark") { mark()?.image != nil && mark()?.window === window }
    guard let toolbar = window.toolbar, let view = mark(),
      let item = toolbar.items.first(where: { $0.view === view }),
      toolbar.centeredItemIdentifiers == [item.itemIdentifier],
      toolbar.items.suffix(3).map(\.label) == ["Settings", "Library", "Add"],
      item.visibilityPriority == .low, view.image?.isTemplate == true,
      view.image?.size == NSSize(width: 96, height: 24),
      window.titleVisibility == .hidden, window.title == "Library",
      window.accessibilityTitle() == "Library"
    else {
      fatalError(
        "lost title or actions \(window.title) \(window.toolbar?.items.map(\.label) ?? [])")
    }
    func swap() {
      guard let settings = toolbar.items.first(where: { $0.label == "Settings" })?.view as? NSButton
      else { fatalError("missing Settings") }
      settings.performClick(nil)
    }
    swap()
    until("invalid image") { mark() == nil && !macWindowImages(host).loader.hasPendingLoads }
    precondition(window.titleVisibility == .visible && window.title == "Library")
    swap()
    until("reload") { mark()?.window === window }
    guard let view = mark(), let item = toolbar.items.first(where: { $0.view === view }) else {
      fatalError("missing replacement")
    }
    guard let sidebar = window.contentViewController as? NSSplitViewController else {
      fatalError("missing sidebar")
    }
    for collapsed in [true, false, true] {
      sidebar.splitViewItems[0].isCollapsed = collapsed
      window.layoutIfNeeded()
      guard mark() === view, view.window === window,
        toolbar.centeredItemIdentifiers == [item.itemIdentifier]
      else { fatalError("sidebar displaced the wordmark") }
    }
    guard abs(view.convert(view.bounds, to: nil).midX - window.frame.width / 2) <= 1 else {
      fatalError("wordmark off center")
    }
    // The width of the window controls and the overflow button varies with AppKit.
    for width in stride(from: 560, through: 260, by: -10) {
      window.setContentSize(NSSize(width: width, height: 600))
      window.layoutIfNeeded()
      if toolbar.visibleItems?.count != toolbar.items.count { break }
    }
    guard toolbar.visibleItems?.contains(item) == false,
      let add = toolbar.visibleItems?.first(where: { $0.label == "Add" }),
      toolbar.visibleItems?.contains(where: { $0.label == "Settings" }) == true,
      let button = add.view as? NSButton
    else { fatalError("actions overflowed before the wordmark") }
    button.performClick(nil)
    until("detail") { mark() == nil && window.titleVisibility == .visible }
    func checkDetailTitle() {
      guard let scene = host.snapshot, window.title == "Mark",
        snapshotDocumentTitle(host, scene).isEmpty
      else { fatalError("wordmark retained a title on Detail") }
    }
    checkDetailTitle()
    guard let rename = toolbar.items.first(where: { $0.label == "Rename" })?.view as? NSButton
    else { fatalError("missing Rename") }
    rename.performClick(nil)
    until("renamed detail") {
      guard let scene = host.snapshot else { return false }
      return scene.all.contains { scene.sideText($0, .chrome) == "Edited" }
    }
    checkDetailTitle()
    guard host.performNavigationBack() else { fatalError("Back failed") }
    window.setContentSize(NSSize(width: 960, height: 600))
    until("Back") { mark()?.image != nil && mark()?.window === window }
    guard window.toolbar === toolbar, toolbar.items.filter({ $0.view is NSImageView }).count == 1,
      window.title == "Library", window.titleVisibility == .hidden
    else { fatalError("Back failed to restore one wordmark") }
  }
}
