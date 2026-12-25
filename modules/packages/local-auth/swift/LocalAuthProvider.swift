import ExactAppModules
import ExactModules

/// Answers an app's calls from one session.
final class ExactLocalAuthModule: ExactModule {
  private let session = ExactLocalAuthSession()

  func canAuthenticate(
    context call: CallContext, args: ExactLocalAuth_CanAuthenticateArgs
  ) async throws -> LocalAuthCapabilities {
    try await session.canAuthenticate(context: call, args: args)
  }

  func authenticate(
    context call: CallContext, args: ExactLocalAuth_AuthenticateArgs
  ) async throws -> LocalAuthResult {
    try await session.authenticate(context: call, args: args)
  }

  override func destroy() { session.close() }
}
