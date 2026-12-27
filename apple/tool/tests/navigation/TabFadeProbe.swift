import UIKit

// A process launched outside an app has no rendered window for UIKit to copy.
private final class BarWindow: UIWindow {
  override func resizableSnapshotView(
    from rect: CGRect, afterScreenUpdates: Bool, withCapInsets: UIEdgeInsets
  ) -> UIView? {
    guard !rect.isEmpty, rect.height < bounds.height, !afterScreenUpdates else { return nil }
    return UIView(frame: rect)
  }
}

@main
@MainActor
final class TabFadeProbe: NSObject, UINavigationControllerDelegate {
  let session = SessionView()
  var hiding = true
  var checked = 0

  func navigationController(
    _ nav: UINavigationController, willShow page: UIViewController, animated: Bool
  ) {
    guard #available(iOS 18, *), animated, let tabs = nav.tabBarController else { return }
    let before = tabs.view.subviews
    prepareTabFade(session, nav, page)
    if hiding {
      let copy = tabs.view.subviews.first { !before.contains($0) }
      check(tabs.isTabBarHidden && copy?.isUserInteractionEnabled == false, "missing bar snapshot")
    } else {
      check(!tabs.isTabBarHidden && tabs.tabBar.superview?.alpha == 0, "bar appeared at once")
    }
    checked += 1
  }

  func check(_ ok: Bool, _ message: String) {
    if !ok {
      fputs("FAIL: \(message)\n", stderr)
      exit(2)
    }
  }

  static func main() {
    guard #available(iOS 18, *) else {
      print("TAB_FADE_SKIPPED")
      return
    }
    let probe = TabFadeProbe()
    let session = probe.session
    let window = BarWindow(frame: UIScreen.main.bounds)
    let owner = UIViewController()
    window.rootViewController = owner
    window.isHidden = false
    session.frame = window.bounds
    owner.view.addSubview(session)
    session.owner = owner
    let root = UIViewController()
    let nav = UINavigationController(rootViewController: root)
    owner.addChild(nav)
    session.addSubview(nav.view)
    nav.view.frame = session.bounds
    nav.didMove(toParent: owner)
    session.navigation[10] = nav

    let snap = Snapshot()
    snap.all = [1, 10, 2, 3, 4]
    snap.parents = [1: -1, 10: 1, 2: 1, 3: 2, 4: 2]
    snap.kids = [1: [10, 2], 2: [3, 4]]
    snap.sideTexts.texts[3] = "4:Home10:house.fill0:"
    snap.sideTexts.texts[4] = "8:Settings4:gear0:"
    session.snapshot = snap
    snap.tabBarRow = ExactSceneTabBar(
      node: 2, outlet: 10, selected_index: 0, hidden: 0, accessory: 0)
    snap.itemRows[3] = ExactSceneTabBarItem(node: 3, bar: 2, ordinal: 0, flags: 1)
    snap.itemRows[4] = ExactSceneTabBarItem(node: 4, bar: 2, ordinal: 1, flags: 0)
    session.syncTabBarHost()
    window.layoutIfNeeded()
    nav.delegate = probe
    func settle() {
      let deadline = Date().addingTimeInterval(10)
      while nav.transitionCoordinator != nil && deadline.timeIntervalSinceNow > 0 {
        RunLoop.main.run(mode: .default, before: deadline)
      }
      probe.check(nav.transitionCoordinator == nil, "transition did not settle")
    }
    snap.tabBarRow?.hidden = 1
    nav.pushViewController(UIViewController(), animated: true)
    nav.view.layoutIfNeeded()
    session.syncTabBarHost()
    settle()
    probe.hiding = false
    nav.popViewController(animated: true)
    nav.view.layoutIfNeeded()
    settle()
    probe.check(probe.checked == 2, "missing animated push or pop")
    probe.check(nav.tabBarController?.tabBar.superview?.alpha == 1, "bar did not return")
    window.isHidden = true
    print("TAB_FADE_PASSED")
  }
}
