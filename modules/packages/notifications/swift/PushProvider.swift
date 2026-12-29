import ExactAppModules
import ExactModules
import UIKit
import UserNotifications

@MainActor
private final class Registration {
  private var pending: CheckedContinuation<PushSubscription, Error>?
  private var timeout: Task<Void, Never>?
  private var cancelled = false

  func begin() async throws -> PushSubscription {
    let granted = try await UNUserNotificationCenter.current().requestAuthorization(options: [
      .alert, .sound, .badge,
    ])
    try Task.checkCancellation()
    guard !cancelled else { throw CancellationError() }
    guard granted else {
      throw ModuleCallError.permissionDenied(detail: "Notifications are off.")
    }
    return try await withCheckedThrowingContinuation { continuation in
      pending = continuation
      timeout = Task { [weak self] in
        do { try await Task.sleep(for: .seconds(30)) } catch { return }
        self?.finish(.failure(URLError(.timedOut)))
      }
      UIApplication.shared.registerForRemoteNotifications()
    }
  }

  func answer(_ result: Result<(Data, String), Error>?) {
    guard let result else { return cancel() }
    guard pending != nil else { return }
    finish(
      result.flatMap { token, environment in
        guard !token.isEmpty else { return .failure(URLError(.badServerResponse)) }
        let hex = token.map { String(format: "%02x", $0) }.joined()
        return .success(
          PushSubscription(token: hex, apnsEnvironment: environment, provider: "apns"))
      })
  }

  func cancel() {
    cancelled = true
    finish(.failure(CancellationError()))
  }

  private func finish(_ result: Result<PushSubscription, Error>) {
    timeout?.cancel()
    timeout = nil
    pending?.resume(with: result)
    pending = nil
  }
}

@MainActor public func exactAnswerPush(
  _ module: ExactModule, _ result: Result<Data, Error>, _ environment: String
) {
  (module as? ExactNotificationsModule)?.pushReply?(result.map { ($0, environment) })
}

extension ExactNotificationsModule {
  func subscribePush(
    context call: CallContext, args: ExactNotifications_SubscribePushArgs
  ) async throws -> PushSubscription {
    guard pushReply == nil else { throw ModuleCallError.busy(resource: "push-registration") }
    let registration = Registration()
    pushReply = registration.answer
    defer { pushReply = nil }
    return try await withTaskCancellationHandler {
      try await registration.begin()
    } onCancel: {
      Task { @MainActor in registration.cancel() }
    }
  }

  func unsubscribePush(
    context call: CallContext, args: ExactNotifications_UnsubscribePushArgs
  ) async throws {
    pushReply?(nil)
    UIApplication.shared.unregisterForRemoteNotifications()
  }
}
