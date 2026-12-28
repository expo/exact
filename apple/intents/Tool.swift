import AppIntents
import UIKit

private enum ToolFailure: LocalizedError {
  case unavailable
  var errorDescription: String? { "Open the app in one window and try the shortcut again." }
}

@MainActor private func toolHost() -> SessionView? {
  let screens = UIApplication.shared.connectedScenes.compactMap {
    ($0.delegate as? SceneDelegate)?.window?.rootViewController as? ScreenController
  }
  guard screens.count == 1, let host = screens.first?.soleSession, host.session != nil else {
    return nil
  }
  return host
}

extension ForegroundContinuableIntent {
  @MainActor fileprivate func callTool(_ action: UInt32, _ result: UInt32, _ input: String)
    async throws -> Double
  {
    if toolHost() == nil {
      if #available(iOS 26.0, *) {
        try await continueInForeground(alwaysConfirm: false)
      } else {
        try await requestToContinueInForeground()
      }
    }
    let deadline = ContinuousClock.now + .seconds(10)
    while toolHost() == nil && ContinuousClock.now < deadline {
      try await Task.sleep(for: .milliseconds(50))
    }
    try Task.checkCancellation()
    guard let host = toolHost() else { throw ToolFailure.unavailable }
    // Queue behind the window's posted input turns and keep the call bound to this window.
    return try await withCheckedThrowingContinuation { reply in
      DispatchQueue.main.async { [weak host] in
        guard let host, host === toolHost(), let session = host.session else {
          return reply.resume(throwing: ToolFailure.unavailable)
        }
        var value = 0.0
        var text = input
        let accepted = text.withUTF8 {
          exact_session_tool(session, action, result, $0.baseAddress, $0.count, &value)
        }
        guard accepted else { return reply.resume(throwing: ToolFailure.unavailable) }
        host.take()
        reply.resume(returning: value)
      }
    }
  }
}
