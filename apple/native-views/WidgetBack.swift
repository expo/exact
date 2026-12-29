#if NAV_CHROME && BACK_GUARDS
  import UIKit

  @MainActor func configureWidgetBack(_ box: SceneNativeViewContainer) {
    guard box.session?.backGuardsActive == true else {
      retireWidgetBack(box)
      return
    }
    if let edge = box.widgetBack {
      if edge.mount == box.nonce { return }
      edge.detach()
    }
    guard let widget = box.instance as? ExactNavigationHistory else { return }
    let edge = WidgetBack(widget.navigationBack, mount: box.nonce)
    box.addGestureRecognizer(edge)
    edge.refresh()
  }

  @MainActor func refreshWidgetBack(_ box: SceneNativeViewContainer) { box.widgetBack?.refresh() }
  @MainActor func retireWidgetBack(_ box: SceneNativeViewContainer) { box.widgetBack?.detach() }

  // A mount can gain or lose input or space without a change to its history or parent.
  @MainActor func refreshWidgetBackOwners(
    _ host: SessionView, _ changed: @autoclosure () -> Set<UInt32>
  ) {
    guard host.backGuardsActive else { return }
    for id in changed() {
      (host.views[id] as? SceneNativeViewContainer)?.widgetBack?.refresh()
    }
  }

  extension SceneNativeViewContainer {
    fileprivate var widgetBack: WidgetBack? {
      gestureRecognizers?.first { $0 is WidgetBack } as? WidgetBack
    }

    fileprivate var acceptsBack: Bool {
      isUserInteractionEnabled && !bounds.isEmpty && shown
    }
  }

  // Leave an explicit route or inspector guard in charge. Two visible widgets
  // cannot both own the single button, even when only one has history.
  @MainActor func widgetBackAction(
    _ host: SessionView, _ entry: ExactSceneEntry, _ controller: UIViewController,
    _ nav: GuardedNavigationController
  ) -> UIAction? {
    guard nav.viewControllers.first !== controller, let scene = host.snapshot else { return nil }
    var selected: WidgetBack?
    for id in scene.children(entry.node) {
      guard let box = host.views[id] as? SceneNativeViewContainer, box.acceptsBack,
        let edge = box.widgetBack, edge.history.view.isDescendant(of: box)
      else { continue }
      if selected != nil { return nil }
      selected = edge
    }
    guard let selected, selected.history.canGoBack() else { return nil }
    return selected.action
  }

  // UIKit copies the action but preserves its identifier.
  @MainActor func widgetOwnsBack(_ item: UINavigationItem) -> Bool {
    item.routeBackAction?.identifier.rawValue.hasPrefix(WidgetBack.prefix) == true
  }

  @MainActor
  private final class WidgetBack: UIScreenEdgePanGestureRecognizer, UIGestureRecognizerDelegate {
    static let prefix = "exact.widget.back."
    let history: ExactNavigationBack
    let mount: UInt64
    private var route: UInt32?
    private var observation: NSKeyValueObservation?
    private var arrow: UIImageView?
    lazy var action = UIAction(identifier: .init(Self.prefix + UUID().uuidString)) {
      [weak self] _ in
      self?.commit()
    }

    init(_ history: ExactNavigationBack, mount: UInt64) {
      self.history = history
      self.mount = mount
      super.init(target: nil, action: nil)
      addTarget(self, action: #selector(drag))
      delegate = self
      observation = history.observe { [weak self] in self?.refresh() }
    }

    func detach() {
      observation = nil
      arrow?.removeFromSuperview()
      let box = view as? SceneNativeViewContainer
      box?.removeGestureRecognizer(self)
      if let route, let host = box?.session, host.backGuardsActive,
        let old = host.entryByNode[route]
      {
        host.updateBackGuard(old)
      }
    }

    func refresh() {
      guard let box = view as? SceneNativeViewContainer, let host = box.session,
        host.backGuardsActive, let scene = host.snapshot
      else { return }
      let edge: UIRectEdge =
        box.effectiveUserInterfaceLayoutDirection == .rightToLeft ? .right : .left
      if edges != edge { edges = edge }
      let previous = route
      route = UInt32(exactly: scene.parent(box.nodeId))
      if previous != route, let previous, let old = host.entryByNode[previous] {
        host.updateBackGuard(old)
      }
      if let route, let entry = host.entryByNode[route] { host.updateBackGuard(entry) }
    }

    private var available: Bool {
      guard let box = view as? SceneNativeViewContainer, box.acceptsBack, box.nonce == mount,
        let route, let host = box.session, host.backGuardsActive,
        let entry = host.entryByNode[route],
        let owner = host.controllers[entry.visit],
        owner.navigationItem.routeBackAction?.identifier == action.identifier,
        let nav = owner.navigationController, host.settledTop(nav) === owner,
        history.view.isDescendant(of: box)
      else { return false }
      return history.canGoBack()
    }

    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
      available
    }

    private func commit() {
      if available { history.goBack() }
    }

    @objc private func drag() {
      guard let view else { return }
      let sign: CGFloat = edges == .right ? -1 : 1
      let distance = sign * translation(in: view).x
      let threshold = view.bounds.width / 2
      switch state {
      case .began, .changed:
        if arrow == nil {
          let icon = UIImageView(image: UIImage(systemName: "chevron.backward.circle.fill"))
          icon.preferredSymbolConfiguration = .init(paletteColors: [
            .systemBackground, view.tintColor,
          ])
          icon.isAccessibilityElement = false
          view.addSubview(icon)
          arrow = icon
        }
        let progress = min(1, max(0, distance / max(1, threshold)))
        let offset = UIAccessibility.isReduceMotionEnabled ? 12 : 48 * progress - 36
        let x = sign > 0 ? offset : view.bounds.width - 40 - offset
        let y = min(view.bounds.height - 40, max(0, location(in: view).y - 20))
        arrow?.frame = CGRect(x: x, y: y, width: 40, height: 40)
        arrow?.alpha = 0.35 + progress * 0.65
      default:
        arrow?.removeFromSuperview()
        arrow = nil
        if state == .ended, threshold > 0, distance + sign * velocity(in: view).x * 0.2 > threshold
        {
          commit()
        }
      }
    }
  }
#endif
