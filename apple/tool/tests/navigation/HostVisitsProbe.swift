import UIKit

// Use the same interactive pop driver as the session navigation probe.
@MainActor final class SessionView: NSObject, UINavigationControllerDelegate {
  let visits: ExactHostVisits
  var interactiveAnimator: InteractivePopAnimator?
  var interactiveDriver: UIPercentDrivenInteractiveTransition?

  init(_ visits: ExactHostVisits) { self.visits = visits }

  func navigationController(
    _ nav: UINavigationController, willShow vc: UIViewController, animated: Bool
  ) {
    visits.navigationController(nav, willShow: vc, animated: animated)
  }

  func navigationController(
    _ nav: UINavigationController, didShow vc: UIViewController, animated: Bool
  ) {
    visits.navigationController(nav, didShow: vc, animated: animated)
  }
}

func check(_ condition: Bool, _ message: String) {
  if !condition {
    print(message)
    exit(1)
  }
}

@main struct HostVisitsProbe {
  @MainActor static func main() {
    let nav = UINavigationController(rootViewController: UIViewController())
    let visits = ExactHostVisits(nav)
    let delegate = SessionView(visits)
    nav.delegate = delegate
    var backs = 0
    visits.onBack = { _, _ in backs += 1 }
    let one = URL(string: "/notes/1")!
    let two = URL(string: "/notes/2")!

    func push(_ url: URL) -> UIViewController {
      let request = visits.request(from: nav.topViewController!, push: url)!
      precondition(request.source === nav.topViewController)
      let editor = UIViewController()
      precondition(visits.accept(request) == url)
      check(visits.accept(request) == nil, "double use")
      nav.pushViewController(editor, animated: false)
      nav.view.layoutIfNeeded()
      precondition(visits.current === editor)
      return editor
    }

    let window = UIWindow(frame: UIScreen.main.bounds)
    window.rootViewController = nav
    window.isHidden = false
    defer { window.isHidden = true }
    nav.view.layoutIfNeeded()
    let first = push(one)
    first.title = "first draft"
    let stale = visits.request(from: first, push: one)!
    let latest = visits.request(from: first, push: two)!
    check(!visits.refuse(stale), "stale request")
    precondition(visits.refuse(latest))
    let second = push(two)
    let third = push(one)
    third.title = "third draft"
    precondition(visits.request(from: first, push: two) == nil)
    let delayed = visits.request(from: third, push: two)!

    let driver = UIPercentDrivenInteractiveTransition()
    delegate.interactiveAnimator = InteractivePopAnimator()
    delegate.interactiveDriver = driver
    nav.popViewController(animated: true)
    func waitFor(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        precondition(Date() < deadline)
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    waitFor { nav.transitionCoordinator?.isInteractive == true && visits.transitioning }
    driver.update(0.35)
    precondition(
      visits.transitioning && visits.accept(delayed) == nil && backs == 0
        && visits.current === third)
    driver.cancel()
    waitFor { nav.transitionCoordinator == nil }
    delegate.interactiveAnimator = nil
    delegate.interactiveDriver = nil
    precondition(
      nav.topViewController === third && backs == 0 && visits.current === third
        && third.title == "third draft")
    check(visits.refuse(delayed), "lost request after cancel")
    precondition(visits.accept(delayed) == nil)
    let discarded = visits.request(from: third, push: two)!
    nav.popViewController(animated: false)
    nav.view.layoutIfNeeded()
    precondition(backs == 1 && visits.current === second)
    visits.navigationController(nav, didShow: second, animated: false)
    precondition(backs == 1 && visits.current === second)
    nav.popViewController(animated: false)
    nav.view.layoutIfNeeded()
    precondition(backs == 2 && visits.current === first && first.title == "first draft")
    precondition(visits.accept(discarded) == nil)
    let live = visits.request(from: first, push: two)!
    precondition(visits.accept(discarded) == nil && visits.accept(stale) == nil)
    precondition(visits.accept(live) == two)
    let replacement = UIViewController()
    nav.setViewControllers([replacement], animated: false)
    nav.view.layoutIfNeeded()
    check(visits.current === replacement && backs == 2, "replacement reported Back")
    print("Restored first draft after two completed pops")
  }
}
