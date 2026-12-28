import AppKit
import IOSurface
import QuartzCore

// What the canonical renderer's pages ask of AppKit (LLP 1172.023.007 D11).

typealias PlatformView = NSView
/// Below every layer that has a `z-index`.
let canonicalDepth = -CGFloat(1 << 34)
/// Whether a link that is not paused always fires. That of a covered window does not.
let canonicalLinkIsSteady = false
/// For how many refreshes after a change AppKit still moves what is in a window.
let canonicalSettling = 2

@MainActor func canonicalIsOpen(_ host: SessionView) -> Bool { !host.retired && host.layer != nil }

@MainActor func canonicalDrawings(_ host: SessionView) -> Data { macCanonicalDrawings() }

/// The engine's font for a face and a size that its lines of glyphs name.
let canonicalFont: CanonicalFont = { session, face, size in
  session.flatMap { macTier2FontRef($0, face, size) }
}

@MainActor func canonicalLink(_ host: SessionView, _ target: Any, _ step: Selector)
  -> CADisplayLink
{
  host.displayLink(target: target, selector: step)
}

/// The views that show a page or a sheet of their own, by the node that each shows.
@MainActor func canonicalParts(_ host: SessionView) -> [UInt32: NSView] {
  var parts = host.routeOwners.panes
  for node in macCanonicalDialogs(host) where isExternallyHostedAppDialog(host, node) {
    parts[node] = host.views[node]
  }
  return parts
}

/// The view that a part is drawn in, and where the corner of the part's node is in it, if the scene
/// does not say.
@MainActor func canonicalHome(_ host: SessionView, _ top: UInt32, _ view: NSView)
  -> (NSView, CGPoint?)
{
  guard top != 0 else { return (view, nil) }
  // A scroll view would move the drawing.
  if let own = host.views[top], !(own is NSScrollView), own.isDescendant(of: view) {
    return (own, .zero)
  }
  return (view, host.snapshot.map { host.placement(top, in: $0).frame.origin })
}

/// Gives the pictures that were decoded before their views were on a page.
@MainActor func canonicalOffer(_ host: SessionView) { host.views.values.forEach(offerMacPicture) }

@MainActor func canonicalLayer(_ view: NSView) -> CALayer? { view.layer }

/// How much farther than the scene says a scroller's view goes, or nil for any other view.
@MainActor func canonicalOverhang(_ host: SessionView, _ id: UInt32, _ view: NSView)
  -> NSEdgeInsets?
{
  view is SceneScrollView ? NSEdgeInsets() : nil
}

/// The layer that a scroller moves with what it holds, and how far it has scrolled.
@MainActor func canonicalMoved(_ view: NSView) -> (CALayer, CGPoint)? {
  guard let scroll = view as? SceneScrollView, let layer = scroll.flippedDoc.layer
  else { return nil }
  let (to, at) = (scroll.contentView.bounds.origin, scroll.flippedDoc.frame.origin)
  return (layer, CGPoint(x: to.x - at.x, y: to.y - at.y))
}

/// The scroll view says itself when it has moved.
@MainActor func canonicalFollow(_: NSView, _: @escaping @MainActor (NSView) -> Void)
  -> NSObjectProtocol?
{
  nil
}

@MainActor func canonicalLook(_ host: SessionView, _ view: NSView) -> CanonicalLook {
  var ground: UInt32 = 0
  if let window = view.window, window.isOpaque {
    view.effectiveAppearance.performAsCurrentDrawingAppearance {
      guard let colour = window.backgroundColor.usingColorSpace(.sRGB) else { return }
      ground = canonicalColour(colour.redComponent, colour.greenComponent, colour.blueComponent)
    }
  }
  return CanonicalLook(
    scale: view.convertToBacking(NSSize(width: 1, height: 1)).width, dark: host.isDarkAppearance,
    ground: ground)
}

/// Puts what the renderer has drawn in a view into pictures of its own, because AppKit's picture of the
/// view leaves out what a GPU has drawn. Returns what the layers held.
@MainActor func canonicalStill(_ host: SessionView, _ view: NSView) -> [(CALayer, Any?)] {
  CanonicalPages.of(host)?.finish()
  var drawn: [(CALayer, Any?)] = []
  var layers = [view.layer].compactMap { $0 }
  while let layer = layers.popLast() {
    layers += layer.sublayers ?? []
    // A view's layer has the view as its delegate, and the renderer's have none.
    guard layer.delegate == nil, let contents = layer.contents,
      CFGetTypeID(contents as CFTypeRef) == IOSurfaceGetTypeID()
    else { continue }
    drawn.append((layer, contents))
    layer.contents = canonicalImage(contents as! IOSurfaceRef)
  }
  return drawn
}

private func canonicalImage(_ surface: IOSurfaceRef) -> CGImage? {
  IOSurfaceLock(surface, .readOnly, nil)
  defer { IOSurfaceUnlock(surface, .readOnly, nil) }
  let (rows, height) = (IOSurfaceGetBytesPerRow(surface), IOSurfaceGetHeight(surface))
  let bytes = Data(bytes: IOSurfaceGetBaseAddress(surface), count: rows * height)
  let info =
    CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
  guard let provider = CGDataProvider(data: bytes as CFData),
    let space = CGColorSpace(name: CGColorSpace.sRGB)
  else { return nil }
  return CGImage(
    width: IOSurfaceGetWidth(surface), height: height, bitsPerComponent: 8, bitsPerPixel: 32,
    bytesPerRow: rows, space: space, bitmapInfo: CGBitmapInfo(rawValue: info), provider: provider,
    decode: nil, shouldInterpolate: false, intent: .defaultIntent)
}
