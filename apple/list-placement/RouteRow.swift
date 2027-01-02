import UIKit

private func mountedInspector(_: some UIView) -> UInt64? { nil }

@MainActor private final class RouteRow: UIView {
  static let key = unsafeBitCast(RouteRow.self, to: UnsafeRawPointer.self)
  weak var link: UIControl?
  weak var sheet: UINavigationController?
  var child: UInt64?
  var returning = false
  var waitingForTake = false
  let source: UInt64
  let destination: String
  let id: UInt32
  let generation: UInt32

  init(_ link: UIControl, _ node: ExactSceneNode, _ visit: UInt64, _ path: String) {
    self.link = link
    source = visit
    destination = path
    id = node.node
    generation = node.generation
    super.init(frame: link.bounds)
    autoresizingMask = [.flexibleWidth, .flexibleHeight]
    isUserInteractionEnabled = false
    backgroundColor = .tertiarySystemFill
  }

  required init?(coder: NSCoder) { nil }

  func update(_ host: SessionView, _ scene: Snapshot) -> Bool {
    guard let link, host.views[id] === link, scene.node(id)?.generation == generation,
      scene.hrefValue(id) == destination, let page = host.controllers[source]
    else { return clear(animated: false) }
    if let child, superview != nil {
      if mountedInspector(host) == child { return clear(animated: false) }
      if host.controllers[child] != nil || sheet.map(host.modals.isRetiring) == true
        || returning || host.pendingPops.values.contains(page)
        || host.pendingModalPops.contains(where: {
          host.modals.navigation[$0] === page.navigationController
        })
      {
        return true
      }
      return clear(animated: !UIAccessibility.isReduceMotionEnabled)
    }

    // Redirects can change the URL. Follow the new visit above the source.
    let entries = host.presentedEntries(scene.entries)
    guard let index = entries.firstIndex(where: { $0.visit == source }),
      let entry = entries[(index + 1)...].last, child == nil || child == entry.visit,
      mountedInspector(host) != entry.visit,
      let nav = page.navigationController
    else { return false }
    child = entry.visit
    if entry.modal_group != 0 && entry.modal_group != entries[index].modal_group {
      // UIKit can defer the presentation until its presenter enters a window.
      guard let stack = host.modals.navigation[entry.modal_group] else { return true }
      sheet = stack
    } else if host.controllers[entry.visit]?.navigationController !== nav {
      // A visible sibling column owns its own selection.
      return false
    }
    link.isSelected = true
    frame = link.bounds
    link.insertSubview(self, at: 0)
    return true
  }

  @discardableResult func clear(animated: Bool) -> Bool {
    link?.isSelected = false
    link = nil
    if animated {
      withAnimationsEnabled {
        UIView.animate(withDuration: 0.25, animations: { self.alpha = 0 }) { _ in
          self.removeFromSuperview()
        }
      }
    } else {
      removeFromSuperview()
    }
    return false
  }
}

extension SessionView {
  fileprivate var routeRows: [RouteRow] {
    get { objc_getAssociatedObject(self, RouteRow.key) as? [RouteRow] ?? [] }
    set {
      objc_setAssociatedObject(
        self, RouteRow.key, newValue.isEmpty ? nil : newValue,
        .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }
}

@MainActor @discardableResult func rememberRouteRow(
  _ host: SessionView, _ id: UInt32, _ path: String
) -> ((Bool) -> Void)? {
  guard let scene = host.snapshot, let link = host.views[id] as? UIControl,
    let node = scene.node(id),
    sequence(first: id, next: { UInt32(exactly: scene.parent($0)) }).contains(where: {
      scene.role($0) == .list
    }),
    let visit = host.controllers.first(where: {
      guard let view = $0.value.viewIfLoaded else { return false }
      return link.isDescendant(of: view)
    })?.key
  else { return nil }
  host.routeRows.removeAll { $0.child == nil }
  let row = RouteRow(link, node, visit, path)
  host.routeRows.append(row)
  return { [weak host, weak row] settled in
    guard let host, let row, row.child == nil else { return }
    if !settled && host.acknowledgement != nil {
      row.waitingForTake = true
    } else {
      host.routeRows.removeAll { $0 === row }
    }
  }
}

@MainActor func finishRouteRowTurn(_ host: SessionView) {
  let rows = host.routeRows
  // An earlier acknowledgement can delay the tap's publication. An empty take ends it too.
  if let row = rows.last, row.waitingForTake && row.child == nil {
    host.routeRows.removeLast()
  }
  // A revision can insert a new first child after navigation has selected the row.
  for row in rows {
    if let link = row.superview, link.subviews.first !== row { link.sendSubviewToBack(row) }
  }
}

@MainActor func syncRouteRows(_ host: SessionView) {
  guard let scene = host.snapshot, !host.routeRows.isEmpty else { return }
  host.routeRows = host.routeRows.filter { $0.update(host, scene) }
}

@MainActor func returnToRouteRow(
  _ host: SessionView, _ page: UIViewController, _ change: UIViewControllerTransitionCoordinator?
) {
  for row in host.routeRows
  where host.controllers[row.source] === page && row.sheet == nil
    && row.superview != nil && !row.returning
  {
    if let change, change.isAnimated, change.viewController(forKey: .to) === page,
      !UIAccessibility.isReduceMotionEnabled
    {
      row.returning = change.animate(alongsideTransition: { _ in row.alpha = 0 }) {
        [weak host] context in
        row.returning = false
        if context.isCancelled {
          row.alpha = 1
        } else {
          row.clear(animated: false)
          host?.routeRows.removeAll { $0 === row }
        }
      }
    }
    if !row.returning, let child = row.child, host.controllers[child] == nil {
      row.clear(animated: false)
      host.routeRows.removeAll { $0 === row }
    }
  }
}

@MainActor func closeRouteRows(_ host: SessionView) {
  for row in host.routeRows { row.clear(animated: false) }
  host.routeRows = []
}

@MainActor func resetRouteRow(_ host: SessionView, _ view: UIView) {
  guard view is UIControl else { return }
  host.routeRows.removeAll { $0.link === view }
  // A fade can still be running after the visit leaves the stack.
  for case let row as RouteRow in view.subviews {
    row.clear(animated: false)
  }
}
