import AppKit

@inline(__always) private func reservedMacToolbar<T>(
  _: T, current: NSToolbar?, fallback: NSToolbar
) -> NSToolbar? {
  current
}

/// Shows a toolbar or takes it away, and keeps the size of the content.
@MainActor func showMacToolbar(
  _ win: NSWindow, _ toolbar: NSToolbar, _ shown: Bool,
  _ updateMinimum: (inout NSRect) -> Void = { _ in }
) {
  let current = win.toolbar
  let next: NSToolbar?
  if shown {
    next = toolbar
  } else if win.reservesWindowButtons {
    next = reservedMacToolbar(win, current: current, fallback: toolbar)
  } else {
    guard current === toolbar else { return }
    next = nil
  }
  guard current !== next else { return }
  // AppKit sizes the window in points even when its content has zoomed bounds.
  let prevSize = win.contentView?.frame.size ?? .zero
  if next != nil, win is ExactWindow,
    let options = Bundle.main.object(forInfoDictionaryKey: "ExactWindow") as? [String: Any],
    options["compactToolbar"] as? Bool == true
  {
    win.toolbarStyle = .unifiedCompact
  }
  var before = win.frame
  win.toolbar = next
  updateMinimum(&before)
  if prevSize.width > 0 && prevSize.height > 0 {
    win.setContentSize(prevSize)
    // The window was too tall until its content shrank back, and AppKit lifts it off the Dock.
    win.keepTop(of: before)
  }
}
