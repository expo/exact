import ExactAppModules
import ExactModules
import Foundation
import Security

final class ExactSignInModule: ExactModule {
  private func session(window: AnyObject? = nil) throws -> ExactSignInSession {
    #if os(macOS)
      let key = "com.apple.developer.applesignin" as CFString
      let values = SecTaskCreateFromSelf(nil).flatMap {
        SecTaskCopyValueForEntitlement($0, key, nil)
      }
      guard (values as? [String])?.contains("Default") == true else {
        throw ModuleCallError.custom(
          code: "MissingEntitlement", message: "Sign the app with Sign in with Apple enabled.")
      }
    #endif
    return ExactSignInSession(
      appleClientId: Bundle.main.bundleIdentifier ?? "", anchorProvider: { window })
  }

  func signInWithApple(
    context call: CallContext, args: ExactSignIn_SignInWithAppleArgs
  ) async throws -> SignInCredential {
    try await context.present(call) { presenter, reply in
      #if os(macOS)
        let window = presenter
      #else
        guard let window = presenter.viewIfLoaded?.window else {
          throw ModuleCallError.cancelled(requestId: call.requestId)
        }
      #endif
      let session = try session(window: window)
      let task = Task<Void, Never> {
        do {
          reply.send(try await session.signInWithApple(context: call, args: args))
        } catch {
          reply.fail(error)
        }
      }
      return { task.cancel() }
    }
  }

  func getAppleCredentialState(
    context call: CallContext, args: ExactSignIn_GetAppleCredentialStateArgs
  ) async throws -> AppleCredentialState {
    try await session().getAppleCredentialState(context: call, args: args)
  }
}
