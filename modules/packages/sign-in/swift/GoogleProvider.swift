import ExactAppModules
import ExactModules

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

class GoogleSignInModule: ExactModule {
  private var active: Task<Void, Never>?
  private var destroyed = false

  override func destroy() {
    destroyed = true
    active?.cancel()
  }

  func signInWithGoogle(
    context call: CallContext, args: ExactSignIn_SignInWithGoogleArgs
  ) async throws -> SignInCredential {
    var task: Task<Void, Never>?
    return try await context.present(call, waitForDismissal: { await task?.value }) {
      presenter, reply in
      guard !destroyed else { throw ModuleCallError.cancelled(requestId: call.requestId) }
      guard active == nil else { throw ModuleCallError.busy(resource: "google-sheet") }
      #if os(macOS)
        let window = presenter
      #else
        guard let window = presenter.viewIfLoaded?.window else {
          throw ModuleCallError.cancelled(requestId: call.requestId)
        }
      #endif
      let session = ExactSignInGoogleSession(
        sessionId: call.sessionId, googleClientId: googleServerClient,
        iosClientId: googleIosClient, anchorProvider: { window })
      let signIn = Task { [weak self] in
        defer { self?.active = nil }
        do {
          reply.send(try await session.signInWithGoogle(context: call, args: args))
        } catch let error as ModuleCallError {
          if case .cancelled = error {
            await Self.waitForDismissal(of: presenter)
          }
          reply.fail(error)
        } catch {
          reply.fail(
            ModuleCallError.custom(code: "SignInFailed", message: "Google sign-in failed."))
        }
      }
      task = signIn
      active = signIn
      return { signIn.cancel() }
    }
  }

  // Programmatic cancellation dismisses the web session without promising
  // a login callback. Wait for any remaining window transition independently.
  private static func waitForDismissal(of presenter: ExactPresenter) async {
    await Task { @MainActor in
      #if os(macOS)
        guard presenter.attachedSheet != nil else { return }
        let ended = NotificationCenter.default.notifications(
          named: NSWindow.didEndSheetNotification, object: presenter)
        for await _ in ended { return }
      #else
        guard
          let transition = presenter.transitionCoordinator
            ?? presenter.presentedViewController?.transitionCoordinator
        else { return }
        let (ended, signal) = AsyncStream.makeStream(of: Void.self)
        if transition.animate(alongsideTransition: nil, completion: { _ in signal.finish() }) {
          for await _ in ended {}
        }
      #endif
    }.value
  }
}
