import UIKit

// UIKit can deliver the command before or after the listener's turn.
struct FocusStop: Equatable { let id, generation: UInt32 }
enum UIKeyboardHIDUsage { case keyboardSpacebar, keyboardReturnOrEnter, keypadEnter }
enum Modifier { case shift, control, alternate, command }
struct Key {
  let keyCode: UIKeyboardHIDUsage
  var modifierFlags: Set<Modifier> = []
}
struct HeldKey {
  struct Focus { var activation: ControlKey? }
  let key: Key
  var focus = Focus()
}
class UIEvent: NSObject {}
class UIPressesEvent: UIEvent {
  struct Press {
    enum Phase { case began }
    var phase = Phase.began
    var key: Key?
  }
  var allPresses: [Press] = []
}
class UIKeyCommand: NSObject {
  enum Behavior { case nonRepeatable }
  var wantsPriorityOverSystemBehavior = false
  var repeatBehavior: Behavior?
  let input: String?
  init(input: String, modifierFlags: Set<Modifier>, action: Selector) { self.input = input }
}
struct Snapshot {
  func isPressLink(_ id: UInt32) -> Bool { id == 2 }
}
enum Kind { case key }
struct NativeTarget { let target = ExactSceneNativeDecision() }
struct ExactSceneNativeDecision {
  var request: UInt64 = 0
  var node: UInt32 = 7
  var generation: UInt32 = 3
  var allowed = 1
}

@MainActor func exact_clock_shown_take_key_decision(
  _ host: SessionView, _ request: UInt64, _ answer: inout ExactSceneNativeDecision
) -> Bool {
  guard let result = host.answers.removeValue(forKey: request) else { return false }
  answer = result
  return true
}
@MainActor func showKeyboardLook(_ host: SessionView) {}

@MainActor final class SessionView: NSObject {
  var session: SessionView? { self }
  var snapshot: Snapshot? = Snapshot()
  var acknowledgement: NSObject?
  var stop = FocusStop(id: 1, generation: 1)
  var heldKeys: [UIKeyboardHIDUsage: HeldKey] = [:]
  var answers: [UInt64: ExactSceneNativeDecision] = [:]
  var runs: [(Bool) -> Void] = []
  var count = 0
  func focusedControl(_ scene: Snapshot) -> FocusStop? { stop }
  func focusView(_ target: FocusStop, _ scene: Snapshot) -> SessionView? { self }
  func canActivate(_ scene: Snapshot, _ id: UInt32) -> Bool { true }
  func activateFromKeyboard() { count += 1 }

  func postNativeInput(_ target: NativeTarget, _ kind: Kind, request: UInt64, value: String) -> Bool
  {
    precondition(request != 0 && answers[request] == nil)
    answers[request] = ExactSceneNativeDecision(request: request, allowed: value == "deny" ? 0 : 1)
    return true
  }
  func runPosted(shown: Bool, completion: @escaping (Bool) -> Void) { runs.append(completion) }
  func down(_ code: UIKeyboardHIDUsage, _ value: String, _ modifiers: Set<Modifier> = []) {
    var held = HeldKey(key: Key(keyCode: code, modifierFlags: modifiers))
    if let old = heldKeys[code] { held.focus = old.focus }
    let posted = postControlKey(self, &held, NativeTarget(), value)
    precondition(modifiers.isEmpty ? posted == true : posted == nil)
    heldKeys[code] = held
  }
}

@main @MainActor struct KeyDecisions {
  static func main() {
    let host = SessionView()
    let keys = host.activationKeys(Snapshot(), host.stop)
    precondition(
      keys.map(\.input) == [" ", "\r"] && keys.allSatisfy { $0.repeatBehavior == .nonRepeatable })
    let link = host.activationKeys(Snapshot(), FocusStop(id: 2, generation: 1))
    precondition(link.map(\.input) == ["\r"])

    host.down(.keyboardSpacebar, "deny", [.shift])
    host.down(.keyboardSpacebar, "allow")
    host.activateControl(keys[0], forEvent: nil)
    host.down(.keyboardReturnOrEnter, "deny")
    host.activateControl(keys[1], forEvent: nil)
    host.down(.keypadEnter, "allow")
    let pad = UIPressesEvent()
    pad.allPresses = [.init(key: Key(keyCode: .keypadEnter))]
    host.activateControl(keys[1], forEvent: pad)
    precondition(host.count == 0)
    for expected in [1, 1, 2] {
      host.runs.removeFirst()(true)
      precondition(host.count == expected)
    }
    host.activateControl(keys[1], forEvent: pad)
    precondition(host.count == 2 && host.answers.isEmpty)

    for value in ["deny", "allow"] {
      host.heldKeys = [:]
      host.down(.keyboardReturnOrEnter, value)
      host.runs.removeFirst()(true)
      host.activateControl(keys[1], forEvent: nil)
      host.activateControl(keys[1], forEvent: nil)
      precondition(host.count == (value == "allow" ? 3 : 2))
    }

    for next in [FocusStop(id: 3, generation: 1), FocusStop(id: 1, generation: 2)] {
      host.heldKeys = [:]
      host.stop = FocusStop(id: 1, generation: 1)
      host.down(.keyboardSpacebar, "allow")
      host.activateControl(keys[0], forEvent: nil)
      host.acknowledgement = NSObject()
      host.runs.removeFirst()(true)
      host.stop = next
      host.acknowledgement = nil
      settleControlKeys(host, true)
      precondition(host.count == 3)
    }
  }
}
