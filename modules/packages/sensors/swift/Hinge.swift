import ExactAppModules
import ExactModules
import UIKit

final class ExactSensorsModule: ExactModule {
  func hingeChanges(context call: CallContext) -> AsyncStream<HingeState> {
    let (stream, output) = AsyncStream<HingeState>.makeStream(bufferingPolicy: .bufferingNewest(1))
    guard #available(iOS 27.1, *), let view = try? context.hingeView(call) else {
      output.yield(HingeState(angle: nil, status: .none))
      output.finish()
      return stream
    }
    let observation = Observation(view, output)
    output.onTermination = { _ in
      Task { @MainActor in observation.stop() }
    }
    return stream
  }
}

@available(iOS 27.1, *)
@MainActor private final class Observation: NSObject {
  private let interaction: UIHingeInteraction

  init(_ view: UIView, _ output: AsyncStream<HingeState>.Continuation) {
    interaction = UIHingeInteraction { _, update in
      guard let hinge = update.hinge else {
        output.yield(HingeState(angle: nil, status: .none))
        return
      }
      let status: HingeStatus
      switch hinge.status {
      case .closed: status = .closed
      case .fullyOpen: status = .fullyOpen
      case .partiallyOpen: status = .partiallyOpen
      default: status = .unknown
      }
      output.yield(HingeState(angle: hinge.angle * 180 / .pi, status: status))
    }
    super.init()
    let center = NotificationCenter.default
    for name in [UIScene.didEnterBackgroundNotification, UIScene.willEnterForegroundNotification] {
      center.addObserver(self, selector: #selector(visibility), name: name, object: nil)
    }
    interaction.isEnabled = view.window?.windowScene?.activationState != .background
    view.addInteraction(interaction)
  }

  @objc private func visibility(_ change: Notification) {
    guard let scene = change.object as? UIScene, interaction.view?.window?.windowScene === scene
    else { return }
    interaction.isEnabled = change.name == UIScene.willEnterForegroundNotification
  }

  func stop() {
    NotificationCenter.default.removeObserver(self)
    interaction.view?.removeInteraction(interaction)
  }
}
