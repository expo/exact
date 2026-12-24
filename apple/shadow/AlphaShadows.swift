import UIKit

func shadowNeedsView(_ snapshot: Snapshot, _ id: UInt32) -> Bool {
  guard snapshot.row(id, .boxshadow) as ExactSceneBoxShadow? != nil else { return false }
  let wire = stringBytes {
    exact_snapshot_side_text(snapshot.raw, SceneTable.boxshadow.rawValue, UInt64(id), $0)
  }
  return ShadowWire.decode(wire)?.contains(where: \.drop) == true
}

/// Each filter sees the preceding result in the original parent's coordinates.
private final class ShadowGroup: UIView {
  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard !isHidden, isUserInteractionEnabled, let child = subviews.first else { return nil }
    let local = convert(point, to: child)
    return takesSceneHit(child) ? sceneHit(child, local, event) : child.hitTest(local, with: event)
  }
}

@MainActor func shadowMount(_ view: UIView) -> UIView {
  var top = view
  while let parent = top.superview as? ShadowGroup { top = parent }
  return top
}

@MainActor func filteredLayer(_ layer: CALayer?) -> Bool {
  layer?.superlayer?.delegate is ShadowGroup
}

@MainActor func alphaShadows(_ layers: [ShadowLayer], _ current: AlphaShadows?) -> AlphaShadows? {
  let drops = layers.filter(\.drop)
  if let chain = current as? FilterChain, chain.specs == drops { return chain }
  current?.clear()
  return drops.isEmpty ? nil : FilterChain(drops)
}

@MainActor private final class FilterChain: AlphaShadows {
  let specs: [ShadowLayer]
  weak var source: UIView?
  var groups: [ShadowGroup] = []
  weak var backing: CALayer?

  init(_ specs: [ShadowLayer]) { self.specs = specs }

  // Opacity and transforms apply once, after the last filter.
  private func movePose(from old: UIView, to new: UIView) {
    new.alpha = old.alpha
    new.layer.transform = old.layer.transform
    new.layer.zPosition = old.layer.zPosition
    old.alpha = 1
    old.layer.transform = CATransform3DIdentity
    old.layer.zPosition = 0
    for key in old.layer.animationKeys() ?? [] {
      guard let curve = old.layer.animation(forKey: key) as? CAPropertyAnimation,
        let path = curve.keyPath, path == "opacity" || path.hasPrefix("transform")
      else { continue }
      new.layer.add(curve, forKey: key)
      old.layer.removeAnimation(forKey: key)
    }
  }

  func clear() {
    if let source {
      if groups.count < specs.count {
        source.layer.shadowOpacity = 0
        source.layer.shadowColor = nil
      }
      if let top = groups.last {
        movePose(from: top, to: source)
        if let parent = top.superview {
          parent.insertSubview(source, belowSubview: top)
          if let backing, filteredLayer(backing) {
            backing.transform = source.layer.transform
            backing.opacity = source.layer.opacity
            backing.zPosition = source.layer.zPosition
            parent.layer.insertSublayer(backing, below: source.layer)
          }
        } else {
          source.removeFromSuperview()
        }
        top.removeFromSuperview()
      }
    }
    groups.removeAll()
    source = nil
    backing = nil
  }

  var input: CALayer? {
    // A clipped text shadow has its own group below the first filter.
    if specs[0].glyph && groups.count == specs.count { return groups.first?.layer }
    return source?.layer
  }

  func place(_ view: UIView?, _ frame: CGRect, _ paint: CALayer?) -> Bool {
    guard let view else {
      clear()
      return false
    }
    let direct = specs[0].glyph && !view.layer.masksToBounds && view.layer.mask == nil
    let count = specs.count - (direct ? 1 : 0)
    let changed = view !== source || groups.count != count
    if changed {
      clear()
      source = view
      if direct { view.layer.shadowPath = nil }
      var child = view
      for _ in 0..<count {
        let group = ShadowGroup()
        child.superview?.insertSubview(group, belowSubview: child)
        group.addSubview(child)
        groups.append(group)
        child = group
      }
      if child !== view { movePose(from: view, to: child) }
    }
    for group in groups where group.bounds != frame {
      group.bounds = frame
      group.center = CGPoint(x: frame.midX, y: frame.midY)
    }
    // Glyph shadows exclude the box. The first filter includes its entire paint.
    if let paint, let input, let parent = input.superlayer, filteredLayer(input) {
      backing = paint
      if paint.superlayer !== parent {
        paint.transform = CATransform3DIdentity
        paint.opacity = 1
        paint.zPosition = 0
        parent.insertSublayer(paint, below: input)
      }
    }
    return changed
  }

  func paint(_ apply: (CALayer, ShadowLayer) -> Void) {
    guard let source else { return }
    if groups.count < specs.count { apply(source.layer, specs[0]) }
    for (group, spec) in zip(groups, specs.suffix(groups.count)) { apply(group.layer, spec) }
  }
}
