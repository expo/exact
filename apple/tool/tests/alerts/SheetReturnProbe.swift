import UIKit

// The engine check exercises the collection keys. This boundary supplies its
// three answers to the presenter, including a list that needs a viewport report.
final class ListAnswer {
  var target: ExactSceneTarget?
  var top: Double = .nan
}

func exact_clock_shown_list_anchor(
  _ session: UnsafeMutableRawPointer, _ target: inout ExactSceneTarget
)
  -> UnsafeMutableRawPointer?
{
  target.node == 4 && target.generation == 1 ? session : nil
}

func exact_clock_shown_release_anchor(_: UnsafeMutableRawPointer) {}

func exact_clock_shown_resolve_anchor(
  _ session: UnsafeMutableRawPointer, _ anchor: UnsafeMutableRawPointer,
  _ target: inout ExactSceneTarget, _ top: inout Double
) -> Bool {
  let answer = Unmanaged<ListAnswer>.fromOpaque(anchor).takeUnretainedValue()
  guard anchor == session, let mount = answer.target else { return false }
  (target, top) = (mount, answer.top)
  return true
}

@main
final class ProbeDelegate: UIResponder, UIApplicationDelegate {
  func application(
    _ application: UIApplication,
    configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let config = UISceneConfiguration(name: "Exact", sessionRole: session.role)
    config.delegateClass = SceneDelegate.self
    return config
  }
}

@MainActor
final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  private var started = false

  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions
  ) {
    let window = UIWindow(windowScene: scene as! UIWindowScene)
    window.rootViewController = UIViewController()
    window.makeKeyAndVisible()
    self.window = window
  }

  func sceneDidBecomeActive(_ scene: UIScene) {
    guard !started else { return }
    started = true
    Task { @MainActor in await run() }
  }

  private func run() async {
    let owner = window!.rootViewController!
    let field = UITextField(frame: CGRect(x: 12, y: 210, width: 240, height: 44))
    field.text = "abcdef"
    owner.view.addSubview(field)
    precondition(field.becomeFirstResponder())
    field.selectedTextRange = field.textRange(
      from: field.position(from: field.beginningOfDocument, offset: 1)!,
      to: field.position(from: field.beginningOfDocument, offset: 4)!)
    field.setMarkedText("bcd", selectedRange: NSRange(location: 0, length: 3))
    func selection(_ range: UITextRange?) -> NSRange? {
      guard field.isFirstResponder, let range else { return nil }
      return NSRange(
        location: field.offset(from: field.beginningOfDocument, to: range.start),
        length: field.offset(from: range.start, to: range.end))
    }
    var failures: [String] = []
    for scenario in [
      "unchanged", "new view", "new generation", "new node", "recycled", "deleted",
      "cancelled", "queued", "late", "covered", "session ended", "second panel", "focus moved",
      "refused", "stale", "disposed",
    ] {
      func check(_ ok: Bool, _ detail: String) {
        if !ok { failures.append("\(scenario) \(detail)") }
      }
      let host = SessionView(frame: owner.view.bounds)
      owner.view.insertSubview(host, belowSubview: field)
      let answer = ListAnswer()
      host.session?.deallocate()
      host.session = Unmanaged.passUnretained(answer).toOpaque()
      defer {
        host.removeFromSuperview()
        withExtendedLifetime(answer) {}
      }
      let snapshot = host.snapshot!
      let dialogs = host.dialogues
      func node(_ id: UInt32, _ kind: SceneKind, _ generation: UInt32 = 1) {
        snapshot.nodes[id] = ExactSceneNode(
          node: id, generation: generation, kind: kind.rawValue, flags: 0, width: 300, height: 180)
        snapshot.all = snapshot.nodes.keys.sorted()
      }
      for id: UInt32 in [1, 2] {
        node(id, .box)
        snapshot.dialogs[id] = ExactSceneDialog(node: id, kind: 1, commanded: 1, closedby: 1)
        snapshot.names[id] = id == 1 ? "Details" : "Other"
      }
      let list = UIScrollView(frame: CGRect(x: 0, y: 0, width: 300, height: 180))
      list.contentSize = CGSize(width: 300, height: 2000)
      host.addSubview(list)
      node(3, .box)
      host.views[3] = list
      func mount(_ id: UInt32, _ generation: UInt32, _ label: String) {
        let button = UIButton(frame: CGRect(x: 0, y: 0, width: 200, height: 44))
        button.accessibilityLabel = label
        list.addSubview(button)
        host.views[id] = button
        node(id, .button, generation)
        snapshot.invocations[id] = ExactSceneInvocation(target: 1, command: 1)
        answer.target = snapshot.nativeTarget(id)?.target
        answer.top = .nan
      }
      mount(4, 1, "Original")
      dialogs.refresh(replaced: [])
      let blocker = UIViewController()
      if scenario == "queued" {
        owner.present(blocker, animated: false)
        blocker.dismiss(animated: true)
      }
      UIView.performWithoutAnimation { check(dialogs.activate(4), "activation") }
      if scenario == "queued" {
        snapshot.nodes[4] = nil
        check(await waitUntil { owner.presentedViewController !== blocker }, "queued dismissal")
        dialogs.retryPendingShows()
      }
      check(await waitUntil { !host.trace.isEmpty && !dialogs.moving }, "presentation")
      check(host.trace == [["show", "Details"]], "show target")
      let before = selection(field.selectedTextRange)
      snapshot.header.revision += 1
      let original = host.views[4]!
      if scenario != "unchanged" {
        original.removeFromSuperview()
        host.views[4] = nil
        snapshot.nodes[4] = nil
        answer.target = nil
      }
      var expected: [[String]] = []
      var late = false
      switch scenario {
      case "unchanged":
        answer.target = snapshot.nativeTarget(4)?.target
        expected = [["close", "Original"]]
      case "new view", "new node", "new generation", "queued":
        mount(scenario == "new node" ? 5 : 4, scenario == "new generation" ? 2 : 1, "Replacement")
        expected = [["close", "Replacement"]]
      case "cancelled":
        mount(5, 2, "Replacement")
        let sheet = dialogs.controllers[1]!
        check(await cancelSwipe(sheet) {}, "interactive dismissal")
        check(await waitUntil { !dialogs.moving && sheet.transitionCoordinator == nil }, "settled")
        check(sheet.presentingViewController != nil && host.trace.count == 1, "cancelled swipe")
        expected = [["close", "Replacement"]]
      case "recycled":
        original.accessibilityLabel = "Another item"
        list.addSubview(original)
        host.views[4] = original
        node(4, .button, 2)
      case "deleted": break
      default:
        late = true
        answer.target = snapshot.nativeTarget(3)?.target
        answer.top = 900
        host.fill = { [weak host] in host?.acknowledgement = true }
      }
      dialogs.refresh(replaced: scenario == "unchanged" ? [] : [4])
      UIView.performWithoutAnimation { dialogs.close(1) }
      check(
        await waitUntil { owner.presentedViewController == nil && !dialogs.moving }, "dismissal")
      await drain()
      if late {
        check(host.acknowledgement != nil && list.contentOffset.y > 0, "request viewport")
        check(host.trace.count == 1, "premature return")
        switch scenario {
        case "second panel":
          dialogs.show(2, animated: false)
          check(await waitUntil { host.trace.count > 1 && !dialogs.moving }, "second presentation")
          expected = [["show", "Other"]]
        case "focus moved":
          NotificationCenter.default.post(
            name: UIAccessibility.elementFocusedNotification, object: nil)
        case "disposed": dialogs.dispose()
        case "covered": snapshot.inertNodes.insert(5)
        case "session ended": snapshot.header.generation += 1
        case "late": expected = [["close", "Replacement"]]
        default: break
        }
        snapshot.header.revision += 1
        mount(5, 2, "Replacement")
        if scenario == "stale" { answer.target?.generation = 1 }
        if scenario != "disposed" { dialogs.refresh(replaced: []) }
        check(host.trace.count == (scenario == "second panel" ? 2 : 1), "before acknowledgement")
        host.acknowledgement = nil
        settleSheetReturn(host, scenario != "refused")
        answer.target?.generation = 2
        settleSheetReturn(host, true)
      }
      print(
        "\(scenario) \(host.trace) editor \(String(describing: selection(field.selectedTextRange)))"
      )
      check(Array(host.trace.dropFirst()) == expected, "received \(host.trace)")
      check(
        before == NSRange(location: 1, length: 3) && before == selection(field.selectedTextRange),
        "editor changed")
      check(
        selection(field.markedTextRange) == before && field.text == "abcdef", "composition changed")
      if scenario == "second panel" {
        UIView.performWithoutAnimation { dialogs.close(2) }
        check(await waitUntil { owner.presentedViewController == nil }, "second dismissal")
      }
    }
    let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    let data = try! JSONSerialization.data(withJSONObject: ["failures": failures])
    print(String(decoding: data, as: UTF8.self))
    fflush(stdout)
    try! data.write(to: dir.appendingPathComponent("sheet-return.json"), options: .atomic)
    exit(0)
  }
}
