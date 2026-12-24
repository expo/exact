import UIKit

func shadowNeedsView(_ snapshot: Snapshot, _ id: UInt32) -> Bool {
  guard snapshot.row(id, .boxshadow) as ExactSceneBoxShadow? != nil else { return false }
  let wire = stringBytes {
    exact_snapshot_side_text(snapshot.raw, SceneTable.boxshadow.rawValue, UInt64(id), $0)
  }
  return ShadowWire.decode(wire)?.contains(where: \.drop) == true
}

/// The view keeps its frame in the original parent's coordinates. Each filter
/// sees the complete alpha produced by the previous one, including its shadow.
private final class ShadowGroup: UIView {
  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard let child = subviews.first else { return nil }
    return child.hitTest(convert(point, to: child), with: event)
  }
}

@MainActor func shadowMount(_ view: UIView) -> UIView {
  var top = view
  while let parent = top.superview as? ShadowGroup { top = parent }
  return top
}

@MainActor func alphaShadows(_ layers: [ShadowLayer]) -> AlphaShadows? {
  let drops = layers.filter(\.drop)
  return drops.isEmpty ? nil : FilterChain(drops)
}

@MainActor private final class FilterChain: AlphaShadows {
  let specs: [ShadowLayer]
  weak var source: UIView?
  var groups: [ShadowGroup] = []

  init(_ specs: [ShadowLayer]) { self.specs = specs }

  func clear() {
    if let source {
      if groups.count < specs.count {
        source.layer.shadowOpacity = 0
        source.layer.shadowColor = nil
      }
      if let top = groups.last {
        if let parent = top.superview {
          parent.insertSubview(source, belowSubview: top)
        } else {
          source.removeFromSuperview()
        }
        top.removeFromSuperview()
      }
    }
    groups.removeAll()
    source = nil
  }

  func place(_ view: UIView?, _ frame: CGRect) -> Bool {
    guard let view else {
      clear()
      return false
    }
    // A clip applies to the input. Give the shadow its own unclipped parent.
    let direct = !view.layer.masksToBounds && view.layer.mask == nil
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
    }
    for group in groups {
      if group.bounds != frame {
        group.bounds = frame
        group.center = CGPoint(x: frame.midX, y: frame.midY)
      }
      if group.layer.zPosition != view.layer.zPosition {
        group.layer.zPosition = view.layer.zPosition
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
