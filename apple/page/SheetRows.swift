import UIKit

// Each insertion into a presented sheet makes UIKit visit the siblings for tint.
// Attach a run of new leaf views together. Keep the parent's coordinate system.
@MainActor private final class SheetRows: UIView {
  var contiguous = true

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    let hit = super.hitTest(point, with: event)
    return hit === self ? nil : hit
  }

  override func willRemoveSubview(_ subview: UIView) {
    super.willRemoveSubview(subview)
    if subviews.count == 1 { removeFromSuperview() }
  }
}

@MainActor func sheetRowGroup(_ object: UIView, in target: UIView) -> UIView? {
  guard let group = object.superview as? SheetRows, group.contiguous,
    group.superview == nil || group.superview === target
  else { return nil }
  return group
}

@MainActor func prepareSheetRows(
  _ host: SessionView, _ order: [UInt32], _ ordered: Set<UInt32>, _ tail: Set<UInt32>
) -> [UIView] {
  guard !host.modals.navigation.isEmpty, let snapshot = host.snapshot else { return [] }
  var groups: [UIView] = []
  var run: [UIView] = []
  var parent: UIView?
  func flush() {
    defer { run.removeAll(keepingCapacity: true) }
    guard let parent else { return }
    if let group = parent as? SheetRows {
      // A later insertion, sort or layer between two members breaks up the run.
      group.contiguous = group.subviews.elementsEqual(run, by: { $0 === $1 })
    } else if run.count >= 12,
      host.modals.navigation.values.contains(where: { nav in
        nav.viewIfLoaded.map { parent.isDescendant(of: $0) } ?? false
      })
    {
      let group = SheetRows(frame: parent.bounds)
      group.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      for view in run { group.addSubview(view) }
      groups.append(group)
    }
  }
  for id in order where ordered.contains(id) || tail.contains(id) {
    guard let view = host.views[id] else {
      if host.independentPaint(id) != nil || snapshot.childCount(id) == 0 { flush() }
      continue
    }
    let next: UIView?
    if let group = view.superview as? SheetRows {
      next = group
    } else if view.superview == nil, view is UILabel || type(of: view) == PlatformBox.self,
      snapshot.childCount(id) == 0, let box = host.placement(id)?.0 as? PlatformBox,
      box.window != nil, box.superview is UIScrollView
    {
      next = box
    } else {
      next = nil
    }
    if parent !== next {
      flush()
      parent = next
    }
    if next != nil { run.append(view) }
  }
  flush()
  return groups
}
