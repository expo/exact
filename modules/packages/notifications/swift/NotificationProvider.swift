import ExactAppModules
import ExactModules
import UserNotifications

final class ExactNotificationsModule: ExactModule {
  var cancelPush: (() -> Void)?
  private var session: ExactNotificationsSession?
  /// Shows reminders in front from the start of the window, also those of an earlier run.
  private var router: ExactNotificationsCenterRouter? = .attach(
    to: UNUserNotificationCenter.current())

  private func session(for call: CallContext) -> ExactNotificationsSession {
    let current =
      session
      ?? ExactNotificationsSession(
        sessionId: call.sessionId, generation: call.generation, allowedSchemes: [], allowedHosts: []
      )
    session = current
    return current
  }

  func scheduleLocal(
    context call: CallContext, args: ExactNotifications_ScheduleLocalArgs
  ) async throws {
    try await session(for: call).scheduleLocal(context: call, args: args)
  }

  func withdraw(_ id: String, _ call: CallContext) throws {
    try session(for: call).cancelLocal(id: id, context: call)
  }

  override func destroy() {
    cancelPush?()
    session?.destroy()
    session = nil
    router?.detach(from: UNUserNotificationCenter.current())
    router = nil
  }
}
