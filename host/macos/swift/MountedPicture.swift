import AppKit

extension SessionView {
  func mountedPictureView(_ id: UInt32, in owner: NSWindow) -> NSView? {
    guard let view = mountedMacView(self, id), view.window === owner,
      !view.isHiddenOrHasHiddenAncestor,
      !view.bounds.isEmpty, snapshot?.node(id) != nil
    else { return nil }
    return view
  }

  /// What draws an element. A box that only arranges its children has no view of its own, so its
  /// picture is what they draw inside its bounds.
  func mountedPicture(_ id: UInt32, in owner: NSWindow) -> MountedPicture? {
    if mountedMacView(self, id) != nil {
      return mountedPictureView(id, in: owner).map {
        MountedPicture(source: $0, bounds: $0.bounds, parts: [])
      }
    }
    guard let snapshot, snapshot.node(id) != nil else { return nil }
    let place = placement(id, in: snapshot)
    let source = place.parent
    let bounds = place.grid.snapRect(place.frame, origin: place.origin, in: source)
    guard source.window === owner, !source.isHiddenOrHasHiddenAncestor, !bounds.isEmpty
    else { return nil }
    var drawn = Set<ObjectIdentifier>()
    var pending = snapshot.children(id)
    while let next = pending.popLast() {
      if let view = mountedMacView(self, next) {
        drawn.insert(ObjectIdentifier(view))
      } else {
        pending += snapshot.children(next)
      }
    }
    // A dialog in the box has another superview, so it stays out of the picture.
    let parts = source.subviews.enumerated().filter {
      drawn.contains(ObjectIdentifier($0.element)) && !$0.element.isHidden
        && !$0.element.bounds.isEmpty
    }.sorted {
      ($0.element.layer?.zPosition ?? 0, $0.offset) < ($1.element.layer?.zPosition ?? 0, $1.offset)
    }
    guard !parts.isEmpty else { return nil }
    return MountedPicture(source: source, bounds: bounds, parts: parts.map(\.element))
  }

  func clipboardPicture(_ id: UInt32) -> MountedPicture? {
    guard let owner = macInputWindow(self), let picture = mountedPicture(id, in: owner) else {
      return nil
    }
    var parent: NSView? = picture.source
    while let next = parent {
      if next.alphaValue <= 0 { return nil }
      parent = next.superview
    }
    return picture
  }

  func clipboardPNG(_ id: UInt32) -> Data? {
    clipboardPicture(id)?.pixels()?.representation(using: .png, properties: [:])
  }
}

@MainActor struct MountedPicture {
  /// The element's view, or the one that holds the parts of a box without a view.
  let source: NSView
  /// In the coordinates of `source`.
  let bounds: CGRect
  /// What to draw from back to front, or nothing to draw `source` itself.
  let parts: [NSView]

  var views: [NSView] { parts.isEmpty ? [source] : parts }

  func pixels() -> NSBitmapImageRep? {
    if parts.isEmpty { return picturePixels(source) }
    guard let page = source.bitmapImageRepForCachingDisplay(in: bounds),
      let context = NSGraphicsContext(bitmapImageRep: page)
    else { return nil }
    NSGraphicsContext.saveGraphicsState()
    defer { NSGraphicsContext.restoreGraphicsState() }
    NSGraphicsContext.current = context
    for part in parts {
      guard let pixels = picturePixels(part) else { return nil }
      var frame = part.frame.offsetBy(dx: -bounds.minX, dy: -bounds.minY)
      if source.isFlipped { frame.origin.y = bounds.height - frame.maxY }
      pixels.draw(
        in: frame, from: .zero, operation: .sourceOver, fraction: part.alphaValue,
        respectFlipped: false, hints: nil)
    }
    return page
  }
}

@MainActor func picturePixels(_ view: NSView) -> NSBitmapImageRep? {
  guard macPictureReady(view), let pixels = view.bitmapImageRepForCachingDisplay(in: view.bounds)
  else { return nil }
  view.cacheDisplay(in: view.bounds, to: pixels)
  return pixels
}
