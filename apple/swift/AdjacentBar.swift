import UIKit

// Work in tab coordinates throughout. A clipping ancestor can hide part
// of the bar or keep one column from reaching the edge of the content.
@MainActor
private func visibleRect(_ view: UIView, in root: UIView) -> CGRect {
  var rect = view.convert(view.bounds, to: root).intersection(root.bounds)
  var next: UIView? = view
  while let parent = next {
    if parent.isHidden || parent.alpha <= 0 { return .null }
    if parent.clipsToBounds || parent is UIWindow {
      rect = rect.intersection(parent.convert(parent.bounds, to: root))
    }
    next = parent.superview
  }
  return rect
}

func adjoiningSide(page: CGRect, content: CGRect, rail: CGRect, pixel: CGFloat) -> UInt32 {
  let shared = page.intersection(content)
  guard !shared.isEmpty, !rail.isEmpty, rail.minY < shared.maxY, rail.maxY > shared.minY else {
    return 1
  }
  if rail.midX < content.midX {
    return rail.minX < content.minX && page.minX <= content.minX + pixel ? 2 : 1
  }
  return rail.maxX > content.maxX && page.maxX >= content.maxX - pixel ? 3 : 1
}

// UIKit can shift the selected controller, reserve space inside it, or
// combine both. Count only the extra reservation beyond the tab safe area.
func sidebarReservation(offset: CGFloat, inherited: CGFloat, safe: CGFloat, extra: CGFloat)
  -> CGFloat
{
  max(0, offset) + max(0, safe - extra - max(0, inherited - offset))
}

@MainActor
func readAdjacentBar(_ owner: UIViewController, _ band: inout ExactNativeBand) {
  guard #available(iOS 18.0, *), let view = owner.viewIfLoaded, let window = view.window else {
    return
  }
  band.available = 1
  band.bar_side = 1
  guard let tabs = owner.tabBarController, let root = tabs.viewIfLoaded, root.window === window,
    let selected = tabs.selectedViewController, let child = selected.viewIfLoaded,
    view.isDescendant(of: child)
  else { return }

  let content: CGRect
  let rail: CGRect
  if root.traitCollection.userInterfaceIdiom == .pad, tabs.mode != .tabBar, !tabs.sidebar.isHidden {
    let left = root.effectiveUserInterfaceLayoutDirection == .leftToRight
    let bounds = root.bounds
    let frame = child.convert(child.bounds, to: root)
    func edge(_ insets: UIEdgeInsets) -> CGFloat { left ? insets.left : insets.right }
    let width = sidebarReservation(
      offset: left ? frame.minX - bounds.minX : bounds.maxX - frame.maxX,
      inherited: edge(root.safeAreaInsets), safe: edge(child.safeAreaInsets),
      extra: edge(selected.additionalSafeAreaInsets))
    let split = bounds.divided(atDistance: width, from: left ? .minXEdge : .maxXEdge)
    content = split.remainder
    rail = split.slice.intersection(visibleRect(root, in: root))
  } else if #available(iOS 27.1, *), root.traitCollection.userInterfaceIdiom == .phone,
    !tabs.isTabBarHidden
  {
    let bar = tabs.tabBar
    guard bar.window === window, FoldHost.verticalBarEdgeCode(of: bar) >= 2,
      bar.bounds.height > bar.bounds.width
    else { return }
    content = tabs.contentLayoutGuide.layoutFrame
    rail = visibleRect(bar, in: root)
  } else {
    return
  }
  band.bar_side = adjoiningSide(
    page: visibleRect(view, in: root), content: content, rail: rail,
    pixel: 1 / root.traitCollection.displayScale)
  if band.bar_side > 1 { band.bar_width = Float(rail.width) }
}
