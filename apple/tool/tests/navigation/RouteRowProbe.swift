import UIKit

// Only RouteRow uses this setting. UIKit still presents the same stack in both runs.
private enum UIAccessibility {
  static let isReduceMotionEnabled = CommandLine.arguments.contains("reduce")
}

extension Snapshot {
  func hrefValue(_ id: UInt32) -> String { names[id] ?? "" }
}

private func closeLinkedHosts(_: some UIView) {}
private func retireLinkedView(_: some UIView, _: UInt32, _: UIView, departing: Bool, held: Bool) {}
private func resetLinkedView(_: some UIView, _: UInt32, _: UIView) {}

// Hold the completion so the test can inspect the row while ModalChain retires its sheet.
private final class Presenter: UIViewController {
  var settled: (() -> Void)?
  override func dismiss(animated: Bool, completion: (() -> Void)? = nil) {
    settled = completion
  }
}

private final class ClosingSheet: UINavigationController {
  let owner = Presenter()
  override var presentingViewController: UIViewController? { owner.settled == nil ? owner : nil }
}

@MainActor func mountedInspector(_ host: SessionView) -> UInt64? {
  host.snapshot?.entries.first { $0.column == 3 }?.visit
}

extension SessionView {
  var acknowledgement: Bool? { true }
}

@main @MainActor struct RouteRowProbe {
  static func main() throws {
    let reduced = UIAccessibility.isReduceMotionEnabled
    var failures: [String] = []
    func check(_ ok: Bool, _ message: String) {
      if !ok { failures.append(message) }
    }
    let home = ExactSceneEntry(visit: 1, node: 10, outlet: 100)
    let detail = ExactSceneEntry(visit: 2, node: 20, outlet: 100)
    let sheet = ExactSceneEntry(
      visit: 3, node: 30, outlet: 100,
      presentation: ScenePresentation.sheet.rawValue, modal_group: 5)
    let window = UIWindow(frame: UIScreen.main.bounds)
    let root = UIViewController()
    window.rootViewController = root
    window.isHidden = false
    defer { window.isHidden = true }
    let host = SessionView(frame: window.bounds)
    let scene = Snapshot()
    host.snapshot = scene
    let page = UIViewController()
    let nav = PopNav(rootViewController: page)
    host.controllers[1] = page
    host.navigation[100] = nav
    host.addSubview(nav.view)
    scene.list = 4
    scene.kids[4] = [5]
    scene.nodes[5] = ExactSceneNode(node: 5)
    scene.sideTexts.texts = [2: "/detail", 3: "/form"]
    scene.entries = [home]
    let link = UIControl(frame: CGRect(x: 0, y: 0, width: 280, height: 50))
    let label = UILabel(frame: link.bounds)
    link.addSubview(label)
    page.view.addSubview(link)
    host.views[5] = link
    func tap(_ path: String) {
      scene.names[5] = path
      rememberRouteRow(host, 5, path)
    }

    // The host has a stack but no window until after the first presentation attempt.
    tap("/form")
    scene.nodes[sheet.node] = ExactSceneNode(node: sheet.node)
    scene.entries.append(sheet)
    try host.presentEntries()
    check(host.modals.navigation[5] == nil, "sheet did not wait for its presenter")
    root.view.addSubview(host)
    host.presentWaitingModals()
    check(host.modals.navigation[5] != nil, "sheet did not retry")
    check(link.isSelected, "deferred sheet lost selection")
    host.backSink = { _ in scene.entries = [home] }
    if let presentation = host.modals.navigation[5]?.presentationController {
      host.presentationControllerWillDismiss(presentation)
      root.dismiss(animated: false)
      host.presentationControllerDidDismiss(presentation)
    }
    check(scene.entries.count == 1, "completed drag did not deliver Back")
    try host.presentEntries()
    check(!link.isSelected, "sheet dismissal left selection")
    resetLinkedView(host, 5, link)

    tap("/form")
    scene.entries.append(sheet)
    let form = ClosingSheet(rootViewController: host.modalEntryController(sheet))
    host.modals.navigation[5] = form
    host.modals.order = [5]
    syncRouteRows(host)
    scene.entries = [home]
    try host.presentEntries()
    check(host.modals.isRetiring(form), "dismissal did not enter retirement")
    check(link.isSelected, "sheet cleared selection before dismissal settled")
    form.owner.settled?()
    form.owner.settled = nil
    check(!link.isSelected && host.routeRows.isEmpty, "settled dismissal kept selection")
    resetLinkedView(host, 5, link)

    var inspector = sheet
    inspector.presentation = ScenePresentation.inspector.rawValue
    inspector.column = 3
    tap("/info")
    scene.entries = [home, inspector]
    syncRouteRows(host)
    check(host.routeRows.isEmpty, "attached inspector kept a pending row")
    scene.entries = [home]
    resetLinkedView(host, 5, link)

    let target = UIViewController()
    func showDetail(modal: Bool = false) {
      host.controllers[2] = target
      scene.entries = [home, detail]
      if modal {
        host.navigation[100] = nil
        host.modals.navigation[5] = nav
        host.modals.outlets[5] = 100
        scene.entries[0].modal_group = 5
        scene.entries[1].modal_group = 5
      }
      nav.setViewControllers([page, target], animated: false)
      syncRouteRows(host)
    }
    func push(modal: Bool = false) {
      tap("/detail")
      showDetail(modal: modal)
    }
    func pop() {
      nav.setViewControllers([page], animated: false)
      scene.entries = [home]
      host.controllers[2] = nil
      syncRouteRows(host)
    }

    scene.names[5] = "/detail"
    rememberRouteRow(host, 5, "/detail")?(true)
    check(host.routeRows.isEmpty, "a no-op tap claimed the next navigation")
    rememberRouteRow(host, 5, "/detail")?(false)
    finishRouteRowTurn(host)
    showDetail()
    check(!link.isSelected, "a deferred no-op tap claimed an unrelated navigation")
    pop()
    resetLinkedView(host, 5, link)
    scene.names[5] = "/old-detail"
    rememberRouteRow(host, 5, "/old-detail")?(false)
    showDetail()
    finishRouteRowTurn(host)
    check(link.isSelected, "deferred redirect lost selection")
    let badge = UIView(frame: link.bounds)
    badge.backgroundColor = .red
    link.insertSubview(badge, at: 0)
    finishRouteRowTurn(host)
    let renderer = UIGraphicsImageRenderer(bounds: link.bounds)
    func pixels() -> Data { renderer.pngData { link.layer.render(in: $0.cgContext) } }
    let selected = pixels()
    resetLinkedView(host, 5, link)
    check(selected == pixels(), "highlight tinted the newly mounted first child")
    badge.removeFromSuperview()
    pop()
    tap("/detail")
    let other = UINavigationController(rootViewController: target)
    host.controllers[2] = target
    scene.entries = [home, detail]
    syncRouteRows(host)
    check(!link.isSelected && link.subviews == [label], "highlighted a sibling column")
    other.viewControllers = []
    pop()

    for action in ["recycle", "retire", "close"] {
      push()
      check(link.isSelected && link.subviews.count == 2, "missing highlight before \(action)")
      check(link.subviews.last === label, "highlight covered the label")
      switch action {
      case "recycle":
        link.isSelected = false
        resetLinkedView(host, 5, link)
      case "retire": retireLinkedView(host, 5, link, departing: false, held: false)
      default: closeLinkedHosts(host)
      }
      check(!link.isSelected && link.subviews == [label], "\(action) kept the highlight")
      check(host.routeRows.isEmpty, "\(action) retained the row")
      pop()
      resetLinkedView(host, 5, link)
    }

    push()
    let plate = link.subviews.first { $0 !== label }
    pop()
    check(!link.isSelected, "return kept selection")
    if reduced {
      check(plate?.superview == nil, "Reduce Motion left a fading plate")
    } else {
      check(plate?.superview === link && plate?.alpha == 0, "return skipped the fade")
    }
    resetLinkedView(host, 5, link)
    check(link.subviews == [label], "recycled a fading plate")

    push()
    let next = UIViewController()
    host.controllers[3] = next
    scene.entries[1].back_guarded = 1
    scene.entries.append(ExactSceneEntry(visit: 3, node: 30, outlet: 100))
    nav.setViewControllers([page], animated: false)
    let history = BackTransition(from: next, to: page, interactive: false)
    nav.transition = history
    host.navigationController(nav, willShow: page, animated: true)
    history.animations.forEach { $0(history) }
    history.complete()
    nav.transition = nil
    host.navigationController(nav, didShow: page, animated: true)
    check(nav.topViewController === next, "guarded history jump was not restored")
    check(link.isSelected && host.routeRows.first?.alpha == 1, "refused history lost selection")
    host.controllers[3] = nil
    pop()
    resetLinkedView(host, 5, link)

    for modal in [false, true] {
      push(modal: modal)
      let highlight = link.subviews.first { $0 !== label }
      func returning(interactive: Bool) -> BackTransition {
        let change = BackTransition(from: target, to: page, interactive: interactive)
        nav.transition = change
        host.navigationController(nav, willShow: page, animated: true)
        change.animations.forEach { $0(change) }
        return change
      }
      let swipe = returning(interactive: true)
      check(highlight?.alpha == (reduced ? 1 : 0), "swipe ignored the motion setting")
      swipe.isCancelled = true
      swipe.complete()
      nav.transition = nil
      check(link.isSelected && highlight?.alpha == 1, "cancelled swipe lost selection")

      host.departingLayers = [target.view.layer]
      scene.entries.removeLast()
      if modal {
        host.pendingModalPops.insert(5)
      } else {
        check(host.stagePop([page], on: nav, from: target, outlet: 100), "pop did not stage")
      }
      host.controllers[2] = nil
      syncRouteRows(host)
      check(link.isSelected && highlight?.alpha == 1, "staged pop faded before willShow")
      let change = returning(interactive: false)
      if reduced {
        check(!link.isSelected && highlight?.superview == nil, "Reduce Motion faded a staged pop")
      } else {
        check(highlight?.alpha == 0 && highlight?.superview === link, "pop missed its coordinator")
      }
      change.complete()
      nav.transition = nil
      host.finishPendingPops()
      check(!link.isSelected && highlight?.superview == nil, "completed pop kept its highlight")
    }
    if failures.isEmpty { print("Route rows passed, reduced motion = \(reduced)") }
    for failure in failures { print("FAIL: \(failure)") }
  }
}
