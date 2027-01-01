import UIKit

/// The window posts keydown before UIKit invokes the command. Either can finish first.
@MainActor final class ControlKey {
  let request = DispatchTime.now().uptimeNanoseconds
  private var allowed: Bool?
  private var action: (() -> Void)?

  func decide(_ allowed: Bool) {
    self.allowed = allowed && action == nil
    if allowed { action?() }
    action = nil
  }

  func perform(_ press: @escaping () -> Void) {
    if let allowed {
      self.allowed = false
      if allowed { press() }
    } else {
      action = press
    }
  }
}

@MainActor func postControlKey(
  _ host: SessionView, _ held: inout HeldKey, _ target: NativeTarget, _ value: String
) -> Bool? {
  guard [.keyboardSpacebar, .keyboardReturnOrEnter, .keypadEnter].contains(held.key.keyCode),
    held.focus.activation == nil, let session = host.session,
    let scene = host.snapshot, host.focusedControl(scene) != nil
  else { return nil }
  let key = ControlKey()
  held.focus.activation = key
  guard host.postNativeInput(target, .key, request: key.request, value: value) else { return false }
  let listener = target.target
  host.runPosted(shown: true) { [weak host] _ in
    var answer = ExactSceneNativeDecision()
    guard host?.session == session, exact_session_native_decision(session, &answer),
      answer.request == key.request, answer.node == listener.node,
      answer.generation == listener.generation
    else { return key.decide(false) }
    key.decide(answer.allowed != 0)
  }
  return true
}

@MainActor func afterControlKey(
  _ host: SessionView, _ input: String?, _ press: @escaping () -> Void
) {
  let held = host.heldKeys
  let key =
    input == " " ? held[.keyboardSpacebar] : held[.keyboardReturnOrEnter] ?? held[.keypadEnter]
  guard let activation = key?.focus.activation else { return press() }
  activation.perform(press)
}
