#if os(macOS)
  import AppKit
#else
  import UIKit

  @inline(__always) private func skipsTransitions(_: some UIView) -> Bool { false }
#endif

/// Only the names cross the scene boundary. Sample positions while the old
/// hierarchy still exists, including the scroll offsets of its ancestors.
@MainActor struct SharedPlace {
  let id: UInt32
  let generation: UInt32
  let point: CGPoint
  let layer: CALayer
  #if os(macOS)
    let view: NSView
    let parent: NSView
  #else
    let view: UIView
    let parent: UIView
  #endif

  let cut: Bool
  var picture: PictureMove?
  var pictureOpacity: Float = 1

  static func names(_ scene: Snapshot) -> [(UInt32, String)] {
    var names: [(UInt32, String)] = []
    withUnsafeMutablePointer(to: &names) { pointer in
      exact_snapshot_visit_shared_labels(scene.raw, pointer) { context, id, bytes, count in
        context!.assumingMemoryBound(to: [(UInt32, String)].self).pointee.append(
          (id, String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)))
      }
    }
    return names
  }

  // A converted edge can miss a flush clip by a rounding error at fractional scales.
  private static func clips(_ box: CGRect, to clip: CGRect) -> Bool {
    !clip.insetBy(dx: -0.001, dy: -0.001).contains(box)
  }

  static func holders(_ host: SessionView, _ scene: Snapshot, presented: Bool)
    -> [String: SharedPlace]
  {
    var result: [String: SharedPlace] = [:]
    var seen = Set<String>()
    holder: for (id, name) in names(scene) {
      guard let node = scene.node(id), let view = host.views[id], let parent = view.superview,
        view.window === host.window, !view.isHidden, !scene.inert(id),
        let layer = view.layer as CALayer?, !layer.bounds.isEmpty
      else { continue }
      let picture = view is SharedPictureView
      #if os(macOS)
        guard !view.isHiddenOrHasHiddenAncestor else { continue }
        let visible = view.visibleRect
        let cut = clips(view.bounds, to: visible)
      #else
        var box = view
        var visible = view.bounds
        var cut = false
        while let outer = box.superview {
          visible = box.convert(visible, to: outer)
          if outer.isHidden || outer.alpha == 0 { continue holder }
          if outer.clipsToBounds || outer === host {
            if clips(visible, to: outer.bounds) { cut = true }
            visible = visible.intersection(outer.bounds)
          }
          box = outer
        }
      #endif
      guard picture || !visible.isEmpty else { continue }
      var opacity = layer.opacity
      if picture {
        for outer in sequence(first: parent, next: \.superview) {
          if outer === host { break }
          guard let ancestor = outer.layer as CALayer? else { continue }
          let shown = presented ? ancestor.presentation() ?? ancestor : ancestor
          if ancestor.opacity == 0 || shown.opacity == 0 { continue holder }
          opacity *= shown.opacity
        }
      }
      guard seen.insert(name).inserted else {
        result[name] = nil
        continue
      }
      if picture {
        var place = SharedPlace(
          id: id, generation: node.generation, point: .zero, layer: layer,
          view: view, parent: parent, cut: cut, pictureOpacity: opacity)
        if presented { place.picture = capturePicture(host, scene, place) }
        result[name] = place
        continue
      }
      guard node.kind == SceneKind.text.rawValue else { continue }
      let shown = presented ? layer.presentation() ?? layer : layer
      let bounds = shown.bounds
      let leading = node.flags & SceneFlag.layoutRtl == 0 ? bounds.minX : bounds.maxX
      let anchor = CGPoint(x: leading, y: bounds.midY)
      var point = view.convert(anchor, to: nil)
      if shown !== layer {
        // Use the view hierarchy for the model. AppKit can attach a new
        // backing layer to its parent only after this commit.
        let live = shown.convert(anchor, to: shown.superlayer)
        let model = layer.convert(anchor, to: layer.superlayer)
        var location = view.convert(anchor, to: parent)
        location.x += live.x - model.x
        location.y += live.y - model.y
        point = parent.convert(location, to: nil)
      }
      result[name] = SharedPlace(
        id: id, generation: node.generation, point: point, layer: layer, view: view, parent: parent,
        cut: cut)
    }
    return result
  }

  func move(from old: SharedPlace, in scene: Snapshot) {
    guard old.id != id || old.generation != generation,
      let row: ExactSceneTransform = scene.row(id, .transform), row.transitions & 16 != 0,
      !row.layout_timing.disabled, row.layout_timing.duration + row.layout_timing.delay > 0
    else { return }
    if view is SharedPictureView {
      old.picture?(self, row.layout_timing)
      return
    }
    guard !(old.view is SharedPictureView) else { return }
    let start = parent.convert(old.point, from: nil)
    let end = parent.convert(point, from: nil)
    let delta = CGPoint(x: start.x - end.x, y: start.y - end.y)
    guard delta != .zero else { return }
    // A newly inserted AppKit layer can still be detached. Its clock
    // will inherit the parent’s speed and offset when AppKit attaches it.
    let clock = (parent.layer as CALayer?) ?? layer
    let now = clock.convertTime(CACurrentMediaTime(), from: nil)
    let move = row.layout_timing.animation("position", from: delta, to: CGPoint.zero, now: now)
    move.isAdditive = true
    layer.add(move, forKey: "exact.label")
    // Draw over the arriving field without moving either view in the focus order.
    let front = row.layout_timing.animation("zPosition", from: 1, to: 1, now: now)
    front.isAdditive = true
    layer.add(front, forKey: "exact.label.front")
  }
}

@MainActor protocol SharedPictureView {}
typealias PictureMove = @MainActor (SharedPlace, ExactSceneTransitionTiming) -> Void
@MainActor private func capturePicture<T>(_: T, _: Snapshot, _: SharedPlace) -> PictureMove? { nil }
@MainActor private func stopPicture<T>(_: T) {}

@MainActor func stopLabel(_ layer: CALayer) {
  stopPicture(layer)
  layer.removeAnimation(forKey: "exact.label")
  layer.removeAnimation(forKey: "exact.label.front")
}

@MainActor func captureLabels(_ host: SessionView, _ scene: Snapshot, _ enabled: Bool)
  -> (() -> Void)?
{
  #if os(macOS)
    let reduced = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
  #else
    let reduced = UIAccessibility.isReduceMotionEnabled
  #endif
  guard enabled, !reduced, !skipsTransitions(host), let window = host.window else {
    for (id, _) in SharedPlace.names(scene) {
      if let layer = host.views[id]?.layer { stopLabel(layer) }
    }
    return nil
  }
  let before = SharedPlace.holders(host, scene, presented: true)
  guard !before.isEmpty else { return nil }
  return {
    guard host.window === window else { return }
    let after = SharedPlace.holders(host, scene, presented: false)
    for (name, old) in before {
      if after[name]?.layer !== old.layer || after[name]?.id != old.id
        || after[name]?.generation != old.generation
      {
        stopLabel(old.layer)
      }
      after[name]?.move(from: old, in: scene)
    }
  }
}
