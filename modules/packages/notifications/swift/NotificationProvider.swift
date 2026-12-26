import ExactAppModules
import ExactModules

final class ExactNotificationsModule: ExactModule {
  var cancelPush: (() -> Void)?
  private var session: ExactNotificationsSession?

  func scheduleLocal(
    context call: CallContext, args: ExactNotifications_ScheduleLocalArgs
  ) async throws {
    let current =
      session
      ?? ExactNotificationsSession(
        sessionId: call.sessionId, generation: call.generation, allowedSchemes: [],
        allowedHosts: [],
        // With a handler the session joins the center's delegate. Without one the system drops a
        // reminder that is posted while the app is in front.
        onTap: { _ in }
      )
    session = current
    try await current.scheduleLocal(context: call, args: args)
  }

  override func destroy() {
    cancelPush?()
    session?.destroy()
    session = nil
  }
}
