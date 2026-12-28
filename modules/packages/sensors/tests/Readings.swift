import ExactAppModules
import ExactModules
import Foundation
import UIKit

extension ExactModuleContext {
  func hingeView(_ call: CallContext) throws -> UIView? { page }
}

@MainActor var page: UIView?

@main struct Readings {
  @MainActor static func main() async {
    let module = ExactSensorsModule(context: ExactModuleContext())
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .app,
      userActivation: false, foreground: true)
    func settle() async { for _ in 0..<20 { await Task.yield() } }

    var readings = module.hingeChanges(context: call).makeAsyncIterator()
    let missing = await readings.next()
    precondition(missing?.status == HingeStatus.none && missing?.angle == nil)
    let end = await readings.next()
    precondition(end == nil, "a page without a hinge kept reading")

    let view = UIView()
    page = view
    var stream: AsyncStream<HingeState>? = module.hingeChanges(context: call)
    var next = stream!.makeAsyncIterator()
    let hinge = view.interactions[0]
    for (from, status) in [
      (UIHinge.Status.closed, HingeStatus.closed), (.partiallyOpen, .partiallyOpen),
      (.fullyOpen, .fullyOpen), (.unknown, .unknown),
    ] {
      hinge.turn(UIHinge(from, .pi / 2))
      let reading = await next.next()
      precondition(reading?.status == status && reading?.angle == 90, "\(from)")
    }
    hinge.turn(nil)
    let gone = await next.next()
    precondition(gone?.status == HingeStatus.none && gone?.angle == nil)

    let center = NotificationCenter.default
    center.post(name: UIScene.didEnterBackgroundNotification, object: UIWindowScene())
    precondition(hinge.isEnabled, "another scene stopped this one")
    let scene = view.window!.windowScene!
    center.post(name: UIScene.didEnterBackgroundNotification, object: scene)
    precondition(!hinge.isEnabled, "the hinge ran in the background")
    center.post(name: UIScene.willEnterForegroundNotification, object: scene)
    precondition(hinge.isEnabled, "the hinge did not return")

    let reader = Task { for await _ in stream! {} }
    await settle()
    reader.cancel()
    stream = nil
    await settle()
    precondition(view.interactions.isEmpty, "the last reader left the hinge on")

    scene.activationState = .background
    let hidden = module.hingeChanges(context: call)
    precondition(!view.interactions[0].isEnabled, "a background read started the hinge")
    center.post(name: UIScene.willEnterForegroundNotification, object: scene)
    precondition(view.interactions[0].isEnabled)
    withExtendedLifetime(hidden) {}
  }
}
