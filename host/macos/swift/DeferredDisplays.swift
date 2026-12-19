struct MacDeferredDisplays {
  private var views: NSHashTable<NSView>?

  static func band(in scroll: SceneScrollView) -> NSRect {
    scroll.contentView.bounds.insetBy(
      dx: -120, dy: -max(240, scroll.contentView.bounds.height * 0.5))
  }

  @MainActor mutating func deferView(_ view: NSView, in scroll: SceneScrollView) -> Bool {
    guard scroll.contentView.bounds.width > 0, scroll.contentView.bounds.height > 0,
      !view.convert(view.bounds, to: scroll.contentView).intersects(Self.band(in: scroll))
    else { return false }
    let table = views ?? NSHashTable<NSView>.weakObjects()
    views = table
    table.add(view)
    return true
  }

  @MainActor func flush(in scroll: SceneScrollView) {
    guard let views, views.count > 0 else { return }
    let band = Self.band(in: scroll)
    for view in views.allObjects
    where view.enclosingScrollView !== scroll
      || view.convert(view.bounds, to: scroll.contentView).intersects(band)
    {
      views.remove(view)
      if view.enclosingScrollView === scroll { view.needsDisplay = true }
    }
  }

  func clear() { views?.removeAllObjects() }
}

@MainActor func deferMacScrollText(_ view: NSView, in scroll: NSScrollView) -> Bool {
  guard let scroll = scroll as? SceneScrollView else { return false }
  return scroll.deferredDisplays.deferView(view, in: scroll)
}
