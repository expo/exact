extension SceneScrollView {
  var displayBand: NSRect {
    contentView.bounds.insetBy(dx: -120, dy: -max(240, contentView.bounds.height * 0.5))
  }

  func flushDeferredDisplays() {
    guard let deferred = deferredDisplays, deferred.count > 0 else { return }
    let band = displayBand
    for view in deferred.allObjects
    where view.enclosingScrollView !== self
      || view.convert(view.bounds, to: contentView).intersects(band)
    {
      deferred.remove(view)
      if view.enclosingScrollView === self { view.needsDisplay = true }
    }
  }
}

@MainActor func deferMacScrollText(_ view: NSView, in scroll: NSScrollView) -> Bool {
  guard let s = scroll as? SceneScrollView,
    s.contentView.bounds.width > 0, s.contentView.bounds.height > 0,
    !view.convert(view.bounds, to: s.contentView).intersects(s.displayBand)
  else { return false }
  let table = s.deferredDisplays ?? NSHashTable<NSView>.weakObjects()
  s.deferredDisplays = table
  table.add(view)
  return true
}
