import UIKit

/// A page grows out of the element that its route names with `navigationSource` and shrinks back
/// into it. UIKit keeps the transition when a tap or a swipe interrupts it.
@MainActor func routeTransition(
  _ host: SessionView, _ entry: ExactSceneEntry, _ page: UIViewController
) {
  guard #available(iOS 18.0, *) else { return }
  let source = entry.source_node
  guard source != 0, !UIAccessibility.isReduceMotionEnabled else {
    page.preferredTransition = nil
    return
  }
  // Without a view on the screen, UIKit uses the middle of the page.
  page.preferredTransition = .zoom { [weak host] _ in
    guard let view = host?.views[source], let window = view.window,
      window.bounds.intersects(view.convert(view.bounds, to: window))
    else { return nil }
    return view
  }
}

/// The page on top while a zoom to it or from it still runs.
@MainActor func zoomingTop(_ nav: UINavigationController) -> UIViewController? {
  guard #available(iOS 18.0, *), let top = nav.topViewController,
    top.viewIfLoaded?.window != nil, !nav.view.isHidden,
    let change = nav.transitionCoordinator, !change.isInteractive, !change.initiallyInteractive,
    change.viewController(forKey: .to) === top,
    let from = change.viewController(forKey: .from)
  else { return nil }
  let page = nav.viewControllers.contains(from) ? top : from
  return page.preferredTransition == nil ? nil : top
}
