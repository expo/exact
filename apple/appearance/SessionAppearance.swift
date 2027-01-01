import UIKit

@MainActor func shareLayer(_ host: SessionView, _ id: UInt32) -> CALayer? { host.layers[id] }

extension SessionView {
  func refreshAppearance() {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    defer { CATransaction.commit() }
    refreshStyles()
    updateViewportGround()
    #if ROUTED_PAINT
      // A stack stays clear only over an opaque ancestor, so ask after the colours changed.
      navigationAncestors.removeAll()
      layoutEntries()
    #endif
    #if NAVIGATION
      showBarsInNewLook()
    #endif
  }

  #if NAVIGATION
    /// From iOS 26, the title and buttons of a scrolled bar can keep the old look after a light or
    /// dark change. UIKit gives them the new one when the bar is shown again.
    private func showBarsInNewLook() {
      guard #available(iOS 26, *) else { return }
      for nav in Array(navigation.values) + modals.navigation.values {
        let bar = nav.navigationBar
        let style = bar.traitCollection.userInterfaceStyle
        guard !nav.isNavigationBarHidden, nav.transitionCoordinator == nil,
          nav.topViewController?.navigationItem.searchController?.isActive != true,
          bar.subviews.contains(where: { $0.traitCollection.userInterfaceStyle != style })
        else { continue }
        nav.setNavigationBarHidden(true, animated: false)
        nav.setNavigationBarHidden(false, animated: false)
      }
    }
  #endif

  func updateViewportGround() {
    guard let host = superview, let screen = host.next as? ScreenController,
      screen.soleSession === self, host.layer.backgroundColor?.alpha == 1
    else { return }
    var root = mountedRoots.first
    #if VIEWPORT
      if viewportCover { root = nil }
    #endif
    let page = stackGround(self)
    var ground = page ?? UIColor.systemBackground
    if page == nil, let root, let paint = layers[root] ?? views[root]?.layer,
      paint.superlayer === layer, !paint.isHidden, paint.opacity == 1,
      paint.mask == nil, paint.cornerRadius == 0,
      paint.frame.insetBy(dx: -0.5, dy: -0.5).contains(bounds),
      let fill = opaqueGroundColor(of: paint, in: host.traitCollection),
      snapshot?.row(root, .paint) as ExactScenePaint? != nil
    {
      ground = fill
    }
    syncClock(screen, self, over: page)
    guard host.backgroundColor != ground else { return }
    host.backgroundColor = ground
    updateStatusBar(self)
  }

  func scrollContainsFocusable(_ scrollId: UInt32, _ snapshot: Snapshot) -> Bool {
    var stack = snapshot.children(scrollId)
    while let id = stack.popLast() {
      if let v = views[id],
        v is UITextField || v is UITextView || v is UIButton || v.canBecomeFocused
      {
        return true
      }
      stack.append(contentsOf: snapshot.children(id))
    }
    return false
  }

  func stackLayer(
    _ layer: CALayer, for view: UIView?, in target: UIView, ordering: Bool, tail: Bool,
    previous: inout CALayer?, moved: inout Bool
  ) {
    if let view {
      if moved || layer.superlayer !== target.layer {
        placeLayer(layer, below: view.layer, in: target.layer)
        reordered(target)
      }
    } else if ordering && !tail {
      let prevL = previous
      let keeps = layer.superlayer === target.layer && orderIndex != nil ? keeping(target) : []
      if !keeps.contains(ObjectIdentifier(layer))
        && (!keeps.isEmpty || layer.superlayer !== target.layer
          || behind(layer, prevL, in: target.layer, target.layer.sublayers ?? []))
      {
        if let prevL, prevL.superlayer === target.layer {
          target.layer.insertSublayer(layer, above: prevL)
        } else {
          target.layer.insertSublayer(layer, at: 0)
          refreshGradient(target)
        }
        reordered(target)
      }
      previous = layer
    } else if tail || layer.superlayer !== target.layer {
      target.layer.addSublayer(layer)
      reordered(target)
      moved = true
    }
  }
}

private func updateStatusBar(_: some UIView) {}
private func stackGround(_: some UIView) -> UIColor? { nil }
private func syncClock(_: some UIViewController, _: some UIView, over _: UIColor?) {}
