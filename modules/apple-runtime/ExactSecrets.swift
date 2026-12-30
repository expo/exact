import ExactModules
import LocalAuthentication
import Security

/// Both calls refer to the worker that supplied the access control, even if a reload
/// replaces the worker while the prompt is on screen.
public typealias ExactSecretPrompt = (
  control: SecAccessControl, set: @MainActor (LAContext?) -> Bool
)

@MainActor
public protocol ExactSecretHost: AnyObject {
  /// With `hold`, the prompt's context serves the name's reads until it is set to nil, and
  /// only a name whose grant declares `hold=` accepts it.
  func beginSecret(_ name: String, hold: Bool) -> ExactSecretPrompt?
}

extension ExactModuleContext {
  public func beginSecret(_ name: String, hold: Bool = false, for call: CallContext) throws
    -> ExactSecretPrompt
  {
    guard let host = try sdk(call, grant: "local-auth").anchor as? any ExactSecretHost else {
      throw ModuleCallError.invalidArgument(
        field: "secret", detail: "Name a protected secret.keep grant of this iOS app.")
    }
    guard let prompt = host.beginSecret(name, hold: hold) else {
      throw ModuleCallError.invalidArgument(
        field: hold ? "hold" : "secret",
        detail: hold
          ? "Declare hold= in the secret.keep grant of this name to hold it."
          : "Name a protected secret.keep grant of this iOS app.")
    }
    return prompt
  }
}
