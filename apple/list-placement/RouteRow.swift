import UIKit

@MainActor private final class RouteRow: UIView {
  static let key = unsafeBitCast(RouteRow.self, to: UnsafeRawPointer.self)
  weak var link: UIControl?
  weak var sheet: UINavigationController?
  var child: UInt64?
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
    if let child {
      if host.controllers[child] != nil || sheet.map(host.modals.isRetiring) == true {
        return true
      }
      return clear(animated: !UIAccessibility.isReduceMotionEnabled)
    }

    // A visible sibling column owns its own selection.
    guard let nav = page.navigationController,
      let entry = host.presentedEntries(scene.entries).last(where: { entry in
        guard entry.visit != source, let target = host.controllers[entry.visit],
          let stack = target.navigationController, stack.topViewController === target,
          stack === nav || host.modals.navigation[entry.modal_group] === stack
        else { return false }
        return stringBytes {
          exact_snapshot_side_text(scene.raw, SceneTable.entry.rawValue, entry.visit, $0)
        } == destination
      })
    else { return false }
    child = entry.visit
    if host.controllers[entry.visit]?.navigationController !== nav {
      sheet = host.modals.navigation[entry.modal_group]
    }
    link.isSelected = true
    frame = link.bounds
    link.addSubview(self)
    return true
  }

  func clear(animated: Bool) -> Bool {
    link?.isSelected = false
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

@MainActor func rememberRouteRow(_ host: SessionView, _ id: UInt32, _ path: String) {
  guard let scene = host.snapshot, let link = host.views[id] as? UIControl,
    let node = scene.node(id),
    sequence(first: id, next: { UInt32(exactly: scene.parent($0)) }).contains(where: {
      scene.role($0) == .list
    }),
    let visit = host.controllers.first(where: {
      guard let view = $0.value.viewIfLoaded else { return false }
      return link.isDescendant(of: view)
    })?.key
  else { return }
  host.routeRows.removeAll { $0.child == nil }
  host.routeRows.append(RouteRow(link, node, visit, path))
}

@MainActor func syncRouteRows(_ host: SessionView) {
  guard let scene = host.snapshot, !host.routeRows.isEmpty else { return }
  host.routeRows = host.routeRows.filter { $0.update(host, scene) }
}

@MainActor func resetRouteRow(_ host: SessionView, _ view: UIView) {
  guard view is UIControl else { return }
  for case let row as RouteRow in view.subviews {
    row.link = nil
    row.removeFromSuperview()
  }
}
