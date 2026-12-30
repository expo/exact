/// An empty toolbar normally reserves the window buttons' position. A fullscreen page
/// that draws its own controls needs only the title bar.
@MainActor func reservedMacToolbar(
  _ window: NSWindow, current: NSToolbar?, fallback: NSToolbar
) -> NSToolbar? {
  guard let host = (window as? ExactWindow)?.sessionView, let scene = host.snapshot
  else { return current }
  let pages = host.routeRoots.toolbarRoutes
  let hidden = scene.entries.contains { entry in
    entry.presentation == ScenePresentation.fullscreen.rawValue && pages.contains(entry.node)
      && (scene.row(entry.node, .chrome) as ExactSceneChrome?)?.mode == 1
  }
  return hidden ? nil : current ?? fallback
}

extension MacToolbarHost {
  @MainActor func observeToolbar(_ window: NSWindow) {
    let center = NotificationCenter.default
    let name = NSWindow.didExitFullScreenNotification
    center.removeObserver(self, name: name, object: nil)
    center.addObserver(self, selector: #selector(restoreWindowToolbar), name: name, object: window)
  }

  // AppKit can restore the toolbar from before it entered its own full-screen Space.
  @MainActor @objc private func restoreWindowToolbar(_ note: Notification) {
    guard let host, !host.retired, let window = host.window, note.object as? NSWindow === window,
      let scene = host.snapshot
    else { return }
    let roots = host.routeRoots
    installMacToolbar(
      host, scene, window, self, self, roots.toolbarRoutes, roots.showBack, roots.backRoute)
    if let bar = window.toolbar, !bar.isVisible { bar.isVisible = true }
  }
}
