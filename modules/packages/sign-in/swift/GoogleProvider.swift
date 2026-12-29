import ExactAppModules
import ExactModules

extension ExactSignInModule {
  func signInWithGoogle(
    context call: CallContext, args: ExactSignIn_SignInWithGoogleArgs
  ) async throws -> SignInCredential {
    var task: Task<Void, Never>?
    return try await context.present(call, waitForDismissal: { await task?.value }) {
      presenter, reply in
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
      task = Task {
        do {
          reply.send(try await session.signInWithGoogle(context: call, args: args))
        } catch let error as ModuleCallError {
          reply.fail(error)
        } catch {
          reply.fail(
            ModuleCallError.custom(code: "SignInFailed", message: "Google sign-in failed."))
        }
      }
      return { task?.cancel() }
    }
  }
}
