import AppIntents
import UIKit

private enum ToolFailure: LocalizedError {
  case unavailable, invalid, missingEntity, failed
  var errorDescription: String? {
    switch self {
    case .unavailable: "Open the app in one window and try the shortcut again."
    case .invalid: "Check the shortcut’s input values and try again."
    case .missingEntity: "This item is no longer available. Choose another item."
    case .failed: "The action failed."
    }
  }
}

@MainActor private func toolHost(start: Bool = false) -> SessionView? {
  guard let app = UIApplication.shared.delegate as? AppDelegate else { return nil }
  let scenes = UIApplication.shared.connectedScenes.compactMap { $0.delegate as? SceneDelegate }
  guard scenes.count <= 1 else { return nil }
  if let pending = app.pendingSession { return pending }
  let window = scenes.first?.window
  // UIKit can connect a background scene without laying out its first window.
  if let screen = window?.rootViewController as? ScreenController, !screen.sessions.isEmpty {
    return screen.soleSession
  }
  return start ? app.windowlessSession() : nil
}

private struct ToolArguments {
  var bytes = Data()

  private mutating func word(_ value: UInt64) {
    withUnsafeBytes(of: value.littleEndian) { bytes.append(contentsOf: $0) }
  }

  private mutating func text(_ value: String) {
    word(UInt64(value.utf8.count))
    bytes.append(contentsOf: value.utf8)
  }

  mutating func string(_ value: String) {
    bytes.append(UInt8(ascii: "s"))
    text(value)
  }

  mutating func number(_ value: Double) {
    bytes.append(UInt8(ascii: "n"))
    word(value.bitPattern)
  }

  mutating func integer(_ value: Int) {
    bytes.append(UInt8(ascii: "i"))
    word(UInt64(bitPattern: Int64(value)))
  }

  mutating func entity(_ value: String, rows: String) {
    bytes.append(UInt8(ascii: "e"))
    text(rows)
    text(value)
  }
}

extension ForegroundContinuableIntent {
  @MainActor fileprivate func callTool(
    _ action: UInt32, _ result: UInt32, _ fails: UInt32, _ input: ToolArguments
  )
    async throws -> (Double, Bool)
  {
    try Task.checkCancellation()
    if toolHost(start: true)?.session == nil {
      if #available(iOS 26.0, *) {
        try await continueInForeground(alwaysConfirm: false)
      } else {
        try await requestToContinueInForeground()
      }
      let deadline = ContinuousClock.now + .seconds(10)
      while toolHost()?.session == nil && ContinuousClock.now < deadline {
        try await Task.sleep(for: .milliseconds(50))
      }
      try Task.checkCancellation()
    }
    guard let host = toolHost() else { throw ToolFailure.unavailable }
    // Queue behind posted input turns and keep the call bound to this session.
    return try await withCheckedThrowingContinuation { reply in
      DispatchQueue.main.async { [weak host] in
        guard let host, host === toolHost(), let session = host.session else {
          return reply.resume(throwing: ToolFailure.unavailable)
        }
        var value = 0.0
        var failed = false
        let status = input.bytes.withUnsafeBytes {
          exact_session_tool(
            session, action, result, fails, $0.bindMemory(to: UInt8.self).baseAddress, $0.count,
            &value, &failed)
        }
        switch status {
        case 1: break
        case 2: return reply.resume(throwing: ToolFailure.missingEntity)
        default: return reply.resume(throwing: ToolFailure.invalid)
        }
        if host.window != nil {
          host.take()
        } else {
          finishWindowlessTurn(host)
        }
        reply.resume(returning: (value, failed))
      }
    }
  }
}

@MainActor private func saveWidgetValues<T>(_: T, immediately: Bool) {}

@MainActor private func finishWindowlessTurn(_ host: SessionView) {
  #if CLOCK && !RESIDENT
    host.wake.rearm(host)
  #endif
  saveWidgetValues(host, immediately: true)
}

#if CLOCK && !RESIDENT
  func finishWindowlessWake(_ host: SessionView) -> Bool {
    MainActor.assumeIsolated {
      guard (UIApplication.shared.delegate as? AppDelegate)?.pendingSession === host else {
        return false
      }
      finishWindowlessTurn(host)
      return true
    }
  }
#endif
