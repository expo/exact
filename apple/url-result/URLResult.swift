import UIKit

extension SessionView {
  @MainActor func answerURL(_ url: URL?, _ id: UInt32, _ query: Bool) {
    guard let target = snapshot?.nativeTarget(id), let owner = session else { return }
    // Even a synchronous refusal must wait until the command drain has returned.
    func report(_ result: String) {
      DispatchQueue.main.async { [weak self] in
        guard let self, session == owner,
          snapshot?.node(id)?.generation == target.target.generation
        else { return }
        nativeInput(target, .urlresult, value: result, reportError: false)
      }
    }
    guard let url else { return report(query ? "unavailable" : "failed") }
    if query {
      report(UIApplication.shared.canOpenURL(url) ? "available" : "unavailable")
    } else {
      UIApplication.shared.open(url) { report($0 ? "opened" : "failed") }
    }
  }
}
