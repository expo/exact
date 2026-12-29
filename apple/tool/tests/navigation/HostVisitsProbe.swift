import UIKit

@main struct HostVisitsProbe {
  @MainActor static func main() {
    let nav = UINavigationController(rootViewController: UIViewController())
    let visits = ExactHostVisits(nav)
    nav.delegate = visits
    var backs = 0
    visits.onBack = { _, _ in backs += 1 }
    let one = URL(string: "/notes/1")!
    let two = URL(string: "/notes/2")!

    func push(_ url: URL) -> UIViewController {
      let request = visits.request(from: nav.topViewController!, push: url)!
      precondition(request.source === nav.topViewController)
      let editor = UIViewController()
      precondition(visits.accept(request) == url)
      precondition(visits.accept(request) == nil)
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
    precondition(!visits.refuse(stale))
    precondition(visits.refuse(latest))
    let second = push(two)
    let third = push(one)
    third.title = "third draft"
    precondition(visits.request(from: first, push: two) == nil)
    let delayed = visits.request(from: third, push: two)!

    // Replay the delegate calls for a cancelled swipe.
    visits.navigationController(nav, willShow: second, animated: true)
    precondition(visits.accept(delayed) == nil && backs == 0 && visits.current === third)
    visits.navigationController(nav, didShow: third, animated: true)
    precondition(backs == 0 && visits.current === third && third.title == "third draft")
    precondition(visits.refuse(delayed))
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
    print("Restored first draft after two completed pops")
  }
}
