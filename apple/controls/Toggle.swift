import UIKit

extension SessionView {
  func bindTogglePress(
    _ toggle: UIControl, _ flags: UInt32, for event: UIControl.Event = .touchUpInside
  ) {
    let listensForPress = flags & (1 << 7) != 0
    let bound = toggle.actions(forTarget: self, forControlEvent: event) != nil
    if listensForPress != bound {
      if listensForPress {
        toggle.addTarget(self, action: #selector(press), for: event)
      } else {
        toggle.removeTarget(self, action: #selector(press), for: event)
      }
    }
  }

  /// A toggle is the control's `input` and then its `change`, as a checkbox's click is
  /// (https://html.spec.whatwg.org/multipage/input.html#checkbox-state-(type=checkbox)).
  /// The face then follows the scene, so a handler that keeps the state turns it back.
  func deliverToggle(_ id: UInt32, _ on: Bool, sync: @escaping () -> Void) {
    guard let snapshot, let n = snapshot.node(id), !snapshot.inert(n.node),
      n.flags & SceneFlag.disabled == 0, let target = snapshot.nativeTarget(id)
    else { return sync() }
    let value = on ? "true" : "false"
    let runs = [SceneNativeEvent.controlinput, .controlchange].filter {
      postNativeInput(target, $0, value: value)
    }.count
    guard runs > 0 else { return sync() }
    // Each run dispatches one posted event; the face follows the last.
    for run in 1...runs {
      runPosted(shown: true, activation: true) { _ in
        if run == runs { sync() }
      }
    }
  }
}
