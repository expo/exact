import UIKit

extension AccessibilityChecks {
  func checkManual(_ host: SessionView, _ scene: Snapshot) {
    if step == 0 { _ = host.accessibilityElements }
    guard
      let last = host.views.values.compactMap({ $0 as? UITextView })
        .first(where: { $0.text.hasPrefix("Last line") })
    else { return poll() }
    records.append([
      "last": last.text ?? "", "marked": last.accessibilityTraits.contains(.causesPageTurn),
    ])
    guard step < 2 else { return finish() }
    guard let button = host.views.values.first(where: { $0 is UIButton }) as? UIButton else {
      failures.append("missing Next")
      return finish()
    }
    step += 1
    waitingFor = scene.header.revision
    button.sendActions(for: .touchUpInside)
    poll()
  }

  func checkDelay(_ host: SessionView, _ scene: Snapshot) {
    func reads(_ name: String) -> Bool { scene.order.contains { scene.text($0) == name } }
    switch step {
    case 0, 2:
      guard reads(step == 0 ? "Page 1" : "Page 2") else { return poll() }
      _ = host.accessibilityElements
      guard host.accessibilityScroll(.next) else {
        failures.append("request refused at step \(step)")
        return finish()
      }
    case 1, 3:
      guard !reads("Tick 0"),
        let release = host.views.values.first(where: {
          $0.accessibilityIdentifier == "release"
        }) as? UIControl
      else { return poll() }
      if host.accessibilityScroll(.next) {
        failures.append("a clock tick allowed a second press at step \(step)")
      }
      if host.announcements.count != step / 2 { failures.append("resumed before the page arrived") }
      release.sendActions(for: .touchUpInside)
    default:
      guard reads("Page 3") else { return poll() }
      records = host.announcements
      host.announcements.removeAll()
      return finish()
    }
    step += 1
    waitingFor = scene.header.revision
    poll()
  }

  func checkReadingRoutes(_ host: SessionView, _ scene: Snapshot) {
    func view(_ name: String) -> UIView? {
      host.views.values.first { $0.accessibilityIdentifier == name }
    }
    guard let window = host.window, window.isKeyWindow,
      let button = view(["open", "next", "show", "turn", "turn"][step]) as? UIControl,
      button.window === window,
      let page = sequence(first: button as UIResponder, next: \.next)
        .compactMap({ $0 as? UIViewController }).first,
      let nav = page.navigationController, nav.topViewController === page,
      nav.transitionCoordinator == nil, !nav.isBeingPresented
    else { return poll() }
    window.layoutIfNeeded()
    let elements = page.view.accessibilityElements ?? []
    let marked = host.views.values.filter { $0.accessibilityTraits.contains(.causesPageTurn) }
    switch step {
    case 0, 2:
      button.sendActions(for: .touchUpInside)
    case 1:
      guard let linked = view("linked"), elements.contains(where: { $0 as? UIView === linked })
      else {
        failures.append("missing linked paragraph")
        return finish()
      }
      if marked.count != 1 || marked.first !== linked {
        failures.append("wrong linked paragraph: \(marked.map { $0.accessibilityLabel })")
      }
      if !page.view.accessibilityScroll(.next) {
        failures.append("the pushed page refused the turn")
        return finish()
      }
    case 3:
      guard let sheet = nav.sheetPresentationController,
        sheet.largestUndimmedDetentIdentifier != nil,
        host.accessibilityElements?.contains(where: { ($0 as? UITextView)?.text == "Behind" })
          == true
      else {
        failures.append("the sheet must leave its presenter readable")
        return finish()
      }
      if marked.count != 1 || marked.first !== view("last") {
        failures.append("the sheet did not mark its last paragraph")
      }
      if !page.view.accessibilityScroll(.next) {
        failures.append("the sheet refused the turn")
        return finish()
      }
    default:
      guard let last = view("last") else { return poll() }
      if !last.accessibilityTraits.contains(.causesPageTurn) {
        failures.append("no mark before disposal")
      }
      records = host.announcements
      host.announcements.removeAll()
      host.dispose()
      if last.accessibilityTraits.contains(.causesPageTurn) {
        failures.append("the disposed reader kept the mark")
      }
      return finish()
    }
    step += 1
    waitingFor = scene.header.revision
    poll()
  }
}
