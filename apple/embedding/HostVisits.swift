import UIKit

/// Keep one delegate per host-owned stack and one controller per visit.
@MainActor public final class ExactHostVisits: NSObject, UINavigationControllerDelegate {
  public final class Request {
    public let url: URL
    public private(set) weak var source: UIViewController?

    fileprivate init(_ url: URL, from source: UIViewController) {
      self.url = url
      self.source = source
    }
  }

  private weak var stack: UINavigationController?
  private var pending: Request?
  private var transitioning = false
  public private(set) var current: UIViewController?
  public var onBack: ((UIViewController, UIViewController) -> Void)?

  public init(_ stack: UINavigationController) {
    self.stack = stack
    current = stack.topViewController
  }

  /// A newer request from this visit supersedes its previous request.
  public func request(from source: UIViewController, push url: URL) -> Request? {
    guard !transitioning, source === current, source === stack?.topViewController else {
      return nil
    }
    let request = Request(url, from: source)
    pending = request
    return request
  }

  /// Push the returned URL in the same main actor turn.
  public func accept(_ request: Request) -> URL? {
    consume(request) ? request.url : nil
  }

  public func refuse(_ request: Request) -> Bool {
    consume(request)
  }

  private func consume(_ request: Request) -> Bool {
    guard !transitioning, pending === request, let current, current === stack?.topViewController
    else { return false }
    pending = nil
    return true
  }

  public func navigationController(
    _ navigationController: UINavigationController, willShow viewController: UIViewController,
    animated: Bool
  ) {
    if navigationController === stack { transitioning = true }
  }

  public func navigationController(
    _ navigationController: UINavigationController, didShow viewController: UIViewController,
    animated: Bool
  ) {
    guard navigationController === stack, viewController === navigationController.topViewController
    else { return }
    transitioning = false
    guard viewController !== current else { return }
    let previous = current
    current = viewController
    pending = nil
    if let previous, !navigationController.viewControllers.contains(where: { $0 === previous }) {
      onBack?(previous, viewController)
    }
  }
}
