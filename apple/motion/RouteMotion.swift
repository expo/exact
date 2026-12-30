import UIKit

/// The exit must outlive the scene row, which disappears before a programmatic pop.
@MainActor private final class RouteMotion {
  static let key = unsafeBitCast(RouteMotion.self, to: UnsafeRawPointer.self)
  let wire: String
  let enter, exit: [MotionAnimSpec]

  init?(_ wire: String) {
    self.wire = wire
    let parts = wire.components(separatedBy: "\n")
    guard parts.count == 2 else { return nil }
    enter = MotionWire.decode(parts[0])?.exit ?? []
    exit = MotionWire.decode(parts[1])?.exit ?? []
  }

  static func of(_ page: UIViewController?) -> RouteMotion? {
    guard let page else { return nil }
    return objc_getAssociatedObject(page, key) as? RouteMotion
  }
}

@MainActor func setRouteMotion(
  _ host: SessionView, _ entry: ExactSceneEntry, _ page: UIViewController
) {
  guard let scene = host.snapshot else { return }
  // A push inside a sheet has its own presentation but shares the sheet's group.
  let plays =
    entry.modal_group == 0
    || scene.entries.first(where: { $0.modal_group == entry.modal_group })?.presentation
      == ScenePresentation.fullscreen.rawValue
  let wire = plays ? routeMotionWire(scene, entry.node) : ""
  guard wire != (RouteMotion.of(page)?.wire ?? "") else { return }
  objc_setAssociatedObject(
    page, RouteMotion.key, RouteMotion(wire),
    .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  if let nav = page.navigationController, nav.topViewController === page {
    RouteSwipe.of(nav)?.updateContentPop()
  }
}

@MainActor func applyRouteMotions(_ host: SessionView, _ revision: Revision) {
  guard routeMotionChanged(revision) else { return }
  // A departing controller keeps its exit until UIKit finishes the pop.
  for entry in host.entryByNode.values {
    if let page = host.controllers[entry.visit] {
      setRouteMotion(host, entry, page)
    }
  }
}

@MainActor func configureFullscreenMotion(_ host: SessionView, _ nav: UINavigationController) {
  nav.transitioningDelegate = host
}

extension SessionView: UIViewControllerTransitioningDelegate {
  func animationController(
    forPresented presented: UIViewController, presenting: UIViewController,
    source: UIViewController
  ) -> UIViewControllerAnimatedTransitioning? {
    RouteAnimator((presented as? UINavigationController)?.viewControllers.first, opening: true)
  }

  func animationController(forDismissed dismissed: UIViewController)
    -> UIViewControllerAnimatedTransitioning?
  {
    RouteAnimator((dismissed as? UINavigationController)?.topViewController, opening: false)
  }

  func navigationController(
    _ nav: UINavigationController,
    animationControllerFor operation: UINavigationController.Operation,
    from fromVC: UIViewController, to toVC: UIViewController
  ) -> UIViewControllerAnimatedTransitioning? {
    let opening = operation == .push
    return RouteAnimator(opening ? toVC : fromVC, opening: opening)
  }

  func navigationController(
    _ nav: UINavigationController,
    interactionControllerFor animationController: UIViewControllerAnimatedTransitioning
  ) -> UIViewControllerInteractiveTransitioning? {
    RouteSwipe.of(nav)?.driver
  }
}

@MainActor private final class RouteAnimator: NSObject, UIViewControllerAnimatedTransitioning {
  let opening: Bool
  let specs: [MotionAnimSpec]
  let duration: Double
  private let progress = UIView()
  private let sampler = MotionHost()
  private weak var page: UIView?

  init?(_ page: UIViewController?, opening: Bool) {
    guard let motion = RouteMotion.of(page) else { return nil }
    self.opening = opening
    specs = opening ? motion.enter : motion.exit
    duration =
      UIAccessibility.isReduceMotionEnabled ? 0 : specs.map { $0.timelineTime(1) }.max() ?? 0
  }

  func transitionDuration(using context: UIViewControllerContextTransitioning?) -> TimeInterval {
    duration
  }

  func animateTransition(using context: UIViewControllerContextTransitioning) {
    let container = context.containerView
    let to = context.viewController(forKey: .to)!
    let from = context.viewController(forKey: .from)!
    let upper = (opening ? to : from).view!
    if let next = context.view(forKey: .to) {
      next.frame = context.finalFrame(for: to)
      if opening {
        container.addSubview(next)
      } else {
        container.insertSubview(next, belowSubview: upper)
      }
    }
    guard duration > 0 else {
      context.completeTransition(!context.transitionWasCancelled)
      return
    }
    page = upper
    progress.alpha = 0
    container.addSubview(progress)
    apply(0)
    // UIKit seeks and reverses this clock during an interactive pop.
    let link = CADisplayLink(target: self, selector: #selector(step))
    link.add(to: .main, forMode: .common)
    UIView.animate(withDuration: duration, delay: 0, options: .curveLinear) {
      self.progress.alpha = 1
    } completion: { _ in
      link.invalidate()
      self.progress.removeFromSuperview()
      upper.alpha = 1
      upper.layer.transform = CATransform3DIdentity
      context.completeTransition(!context.transitionWasCancelled)
    }
  }

  @objc private func step() {
    if let fraction = progress.layer.presentation()?.opacity {
      apply(duration * Double(fraction))
    }
  }

  private func apply(_ time: Double) {
    guard let page else { return }
    let basis = KeyframeBasis(size: page.bounds.size, alpha: 1, transform: MotionRestTransform())
    var pose = MotionPose()
    for spec in specs {
      if let p = MotionHost.directedProgress(spec, atLocalTime: time) {
        pose.merge(
          sampler.sampleSpec(spec, atProgress: p, before: spec.beforeFlag(at: time), basis: basis))
      }
    }
    page.alpha = CGFloat(pose.opacity ?? 1)
    page.layer.transform = sampler.makeTransform(for: pose, restTransform: basis.transform)
  }
}

@MainActor func installRouteSwipe(_ host: SessionView, _ nav: UINavigationController) {
  if RouteSwipe.of(nav) == nil {
    objc_setAssociatedObject(
      nav, RouteSwipe.key, RouteSwipe(nav), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  RouteSwipe.of(nav)?.updateContentPop()
}

@MainActor private final class RouteSwipe: NSObject, UIGestureRecognizerDelegate {
  static let key = unsafeBitCast(RouteSwipe.self, to: UnsafeRawPointer.self)
  weak var nav: UINavigationController?
  var driver: UIPercentDrivenInteractiveTransition?

  static func of(_ nav: UINavigationController) -> RouteSwipe? {
    objc_getAssociatedObject(nav, key) as? RouteSwipe
  }

  init(_ nav: UINavigationController) {
    super.init()
    self.nav = nav
    let edge = UIScreenEdgePanGestureRecognizer(target: self, action: #selector(drag))
    edge.edges = nav.view.effectiveUserInterfaceLayoutDirection == .rightToLeft ? .right : .left
    edge.delegate = self
    nav.view.addGestureRecognizer(edge)
    nav.interactivePopGestureRecognizer?.require(toFail: edge)
  }

  private var suspendedContentPop = false

  func updateContentPop() {
    guard #available(iOS 26, *), let nav, let content = nav.interactiveContentPopGestureRecognizer
    else { return }
    if RouteMotion.of(nav.topViewController) != nil {
      if content.isEnabled {
        content.isEnabled = false
        suspendedContentPop = true
      }
    } else if suspendedContentPop {
      content.isEnabled = true
      suspendedContentPop = false
    }
  }

  func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
    guard let nav, nav.view.bounds.width > 0, nav.viewControllers.count > 1,
      nav.transitionCoordinator == nil,
      nav.presentedViewController == nil, let page = nav.topViewController,
      page.navigationItem.allowsPopGesture, RouteMotion.of(page) != nil
    else { return false }
    return true
  }

  @objc private func drag(_ edge: UIScreenEdgePanGestureRecognizer) {
    guard let nav, nav.view.bounds.width > 0 else {
      driver?.cancel()
      driver = nil
      return
    }
    let sign: CGFloat = edge.edges == .right ? -1 : 1
    let fraction = min(1, max(0, sign * edge.translation(in: nav.view).x / nav.view.bounds.width))
    switch edge.state {
    case .began:
      guard !UIAccessibility.isReduceMotionEnabled,
        RouteMotion.of(nav.topViewController)?.exit.contains(where: { $0.timelineTime(1) > 0 })
          == true
      else { return }
      driver = UIPercentDrivenInteractiveTransition()
      if nav.popViewController(animated: true) == nil { driver = nil }
    case .changed:
      driver?.update(fraction)
    case .ended:
      if fraction + sign * edge.velocity(in: nav.view).x * 0.2 / nav.view.bounds.width > 0.5 {
        if let driver {
          driver.finish()
        } else if gestureRecognizerShouldBegin(edge) {
          nav.popViewController(animated: false)
        }
      } else {
        driver?.cancel()
      }
      driver = nil
    case .failed, .cancelled:
      driver?.cancel()
      driver = nil
    default: break
    }
  }
}
