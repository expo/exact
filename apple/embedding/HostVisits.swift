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
  private let shownStack = NSHashTable<UIViewController>(options: [
    .weakMemory, .objectPointerPersonality,
  ])
  public private(set) var transitioning = false
  public private(set) var current: UIViewController?
  public var onBack: ((UIViewController, UIViewController) -> Void)?

  public init(_ stack: UINavigationController) {
    self.stack = stack
    current = stack.topViewController
    super.init()
    remember(stack)
  }

  private func remember(_ stack: UINavigationController) {
    shownStack.removeAllObjects()
    for controller in stack.viewControllers { shownStack.add(controller) }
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
    guard !transitioning, pending === request, let current, request.source === current,
      current === stack?.topViewController
    else { return false }
    pending = nil
    return true
  }

  public func navigationController(
    _ navigationController: UINavigationController, willShow viewController: UIViewController,
    animated: Bool
  ) {
    guard navigationController === stack else { return }
    transitioning = true
    navigationController.transitionCoordinator?.animate(alongsideTransition: nil) {
      [weak self] context in
      guard context.isCancelled, let self, self.stack?.topViewController === self.current else {
        return
      }
      self.transitioning = false
    }
  }

  public func navigationController(
    _ navigationController: UINavigationController, didShow viewController: UIViewController,
    animated: Bool
  ) {
    guard navigationController === stack, viewController === navigationController.topViewController
    else { return }
    transitioning = false
    let returning = shownStack.contains(viewController)
    remember(navigationController)
    guard viewController !== current else { return }
    let previous = current
    current = viewController
    pending = nil
    if returning, let previous,
      !navigationController.viewControllers.contains(where: { $0 === previous })
    {
      onBack?(previous, viewController)
    }
  }
}
