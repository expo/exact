import AppKit

extension MacShare {
  /// Groups and overflow items have no button view. Open their picker at the toolbar’s trailing edge.
  func toolbarAnchor(_ id: UInt32, _ window: NSWindow) -> (NSView, NSRect)? {
    guard let toolbar = window.toolbar, toolbar.delegate is MacToolbarHost,
      let item = macToolbarAnchor(toolbar, id, requireEnabled: false)
    else { return nil }
    if item.isVisible, let view = item.view, view.window != nil, !view.bounds.isEmpty {
      return (view, view.bounds)
    }
    guard let content = window.contentView else { return nil }
    let page = content.convert(window.contentLayoutRect, from: nil)
    let trailing = NSApp.userInterfaceLayoutDirection == .rightToLeft ? page.minX : page.maxX - 1
    let top = content.isFlipped ? page.minY : page.maxY - 1
    return (content, NSRect(x: trailing, y: top, width: 1, height: 1))
  }
}
