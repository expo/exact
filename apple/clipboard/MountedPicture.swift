import UIKit

extension SessionView {
  func mountedPictureView(_ id: UInt32, in window: UIWindow) -> UIView? {
    guard let view = views[id], view.window === window, !view.bounds.isEmpty,
      snapshot?.node(id) != nil
    else { return nil }
    var parent: UIView? = view
    while let next = parent {
      if next.isHidden || next.alpha <= 0 { return nil }
      parent = next.superview
    }
    return view
  }

  /// What draws an element. A box that only arranges its children has no view of its own, so its
  /// picture is what they draw inside its bounds.
  func mountedPicture(_ id: UInt32, in window: UIWindow) -> MountedPicture? {
    if views[id] != nil {
      return mountedPictureView(id, in: window).map {
        MountedPicture(source: $0, bounds: $0.bounds, parts: [])
      }
    }
    guard let snapshot, let (source, frame) = placement(id), source.window === window,
      !frame.isEmpty
    else { return nil }
    var parent: UIView? = source
    while let next = parent {
      if next.isHidden || next.alpha <= 0 { return nil }
      parent = next.superview
    }
    var drawn = Set<ObjectIdentifier>()
    var pending = [id]
    while let next = pending.popLast() {
      if let view = views[next] {
        drawn.insert(ObjectIdentifier(view.layer))
      } else {
        if let layer = independentPaint(next) { drawn.insert(ObjectIdentifier(layer)) }
        pending += snapshot.children(next)
      }
    }
    // A dialog in the box has another superlayer, so it stays out of the picture.
    let parts = (source.layer.sublayers ?? []).enumerated().filter {
      drawn.contains(ObjectIdentifier($0.element)) && !$0.element.isHidden
    }.sorted { ($0.element.zPosition, $0.offset) < ($1.element.zPosition, $1.offset) }
    guard !parts.isEmpty else { return nil }
    return MountedPicture(source: source, bounds: frame, parts: parts.map(\.element))
  }

  /// `Style.swift` replaces this in an app that paints boxes without views.
  @inline(__always) private func independentPaint<T>(_: T) -> CALayer? { nil }

  func clipboardPNG(_ id: UInt32) -> Data? {
    // A fullscreen route is in the window while this view is out of it.
    guard let window = views[id]?.window ?? placement(id)?.0.window,
      let picture = mountedPicture(id, in: window), picture.ready
    else { return nil }
    return picture.render().pngData()
  }
}

@MainActor struct MountedPicture {
  /// The element's view, or the one that holds the parts of a box without a view.
  let source: UIView
  /// In the coordinates of `source`.
  let bounds: CGRect
  /// What to draw from back to front, or nothing to draw `source` itself.
  let parts: [CALayer]

  var views: [UIView] {
    parts.isEmpty ? [source] : parts.compactMap { $0.delegate as? UIView }
  }
  var ready: Bool { views.allSatisfy(pictureReady) }

  func render() -> UIImage {
    if parts.isEmpty { return renderSharePicture(source) }
    let format = UIGraphicsImageRendererFormat.preferred()
    format.scale = source.traitCollection.displayScale
    return UIGraphicsImageRenderer(bounds: bounds, format: format).image { context in
      let page = context.cgContext
      for part in parts {
        let (box, anchor) = (part.bounds, part.anchorPoint)
        page.saveGState()
        page.translateBy(x: part.position.x, y: part.position.y)
        page.concatenate(part.affineTransform())
        page.translateBy(
          x: -box.minX - box.width * anchor.x, y: -box.minY - box.height * anchor.y)
        if let view = part.delegate as? UIView {
          renderSharePicture(view).draw(in: box)
        } else {
          part.render(in: page)
        }
        page.restoreGState()
      }
    }
  }
}

@MainActor func pictureReady(_ view: UIView) -> Bool {
  guard let image = view as? UIImageView else { return true }
  return resolvedSceneImage(image) != nil
}

@MainActor func renderSharePicture(_ view: UIView) -> UIImage {
  let format = UIGraphicsImageRendererFormat.preferred()
  format.scale = view.traitCollection.displayScale
  return UIGraphicsImageRenderer(bounds: view.bounds, format: format).image { context in
    if !view.drawHierarchy(in: view.bounds, afterScreenUpdates: true) {
      context.cgContext.clear(view.bounds)
      view.layer.render(in: context.cgContext)
    }
  }
}

@MainActor @inline(__always)
private func resolvedSceneImage<T: UIImageView>(_ view: T) -> UIImage? { view.image }
