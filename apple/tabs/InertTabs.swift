import ObjectiveC
import UIKit

/// UIKit can report a sidebar frame for a floating tab. The collection index distinguishes
/// tabs with the same spoken name. UIKit reuses cells, so refresh them at layout and when
/// reading the accessibility tree.
@MainActor func hideInertTabs(_ host: TabBarHost) {
  let held = objc_getAssociatedObject(host, HiddenTabs.key) as? HiddenTabs
  for view in held?.views.allObjects ?? [] { setInert(view, false) }
  held?.views.removeAllObjects()
  guard let bar = host.tabController, host.currentItems.contains(where: \.inert) else { return }
  let hidden = held ?? HiddenTabs()
  objc_setAssociatedObject(host, HiddenTabs.key, hidden, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)

  let root: UIView = bar.view
  var frames: [CGRect] = []
  if #available(iOS 18.0, *) {
    frames = zip(host.currentItems, bar.tabs).filter(\.0.inert).compactMap { $1.frame(in: root) }
      .filter { !$0.isEmpty }
  }
  let labels = Set(host.currentItems.filter(\.inert).map(\.label))
    .subtracting(host.currentItems.filter { !$0.inert }.map(\.label))
  func cell(_ view: UIView) -> UIView? {
    sequence(first: view, next: \.superview).prefix { $0 !== root }
      .first { $0 is UICollectionViewCell }
  }
  func shows(_ view: UIView) -> Bool {
    let frame = view.convert(view.bounds, to: root)
    if frames.contains(where: { near($0, frame) && near(frame, $0) }) { return true }
    // Both the floating bar and sidebar can be mounted. Match each in its own collection,
    // where the fixed tabs keep their authored order even in a right-to-left layout.
    if view is UICollectionViewCell || view.accessibilityLabel != nil,
      let item = cell(view) as? UICollectionViewCell,
      let collection = sequence(first: view, next: \.superview)
        .first(where: { $0 is UICollectionView }) as? UICollectionView,
      let path = collection.indexPath(for: item),
      collection.numberOfItems(inSection: path.section) == host.currentItems.count,
      host.currentItems.indices.contains(path.item)
    {
      let tab = host.currentItems[path.item]
      if view.accessibilityLabel == tab.label
        || (item.contentConfiguration as? UIListContentConfiguration)?.text == tab.title
      {
        return tab.inert
      }
    }
    guard let label = view.accessibilityLabel, labels.contains(label) else { return false }
    return cell(view) != nil || view.isDescendant(of: bar.tabBar)
  }

  let pages = host.slotControllers.compactMap(\.viewIfLoaded)
  var rest = host.shownChrome()
  while let view = rest.popLast() {
    if pages.contains(where: { $0 === view }) { continue }
    guard shows(view) else {
      rest += view.subviews
      continue
    }
    let drawn = cell(view) ?? view
    setInert(drawn, true)
    hidden.views.add(drawn)
  }
}

private final class HiddenTabs {
  static let key = unsafeBitCast(HiddenTabs.self, to: UnsafeRawPointer.self)
  let views = NSHashTable<UIView>.weakObjects()
}

private func near(_ outer: CGRect, _ inner: CGRect) -> Bool {
  outer.insetBy(dx: -0.5, dy: -0.5).contains(inner)
}

@MainActor private func setInert(_ view: UIView, _ inert: Bool) {
  view.accessibilityElementsHidden = inert
  view.isUserInteractionEnabled = !inert
}
