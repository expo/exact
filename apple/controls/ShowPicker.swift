import UIKit

@inline(__always) private func isSystemPicker(_: some UIView, _: UIView) -> Bool { false }

extension SessionView {
  func showPicker(_ id: UInt32) {
    guard let button = views[id] as? UIButton, button.window != nil, button.isEnabled,
      let snapshot, let node = snapshot.node(id), !snapshot.inert(id),
      snapshot.acceptsTarget(id, generation: node.generation),
      isSystemPicker(self, button) || node.kind == SceneKind.select.rawValue
    else { return }
    // A select needs a rendered menu anchor. Inputs can use a separate button.
    if node.kind == SceneKind.select.rawValue {
      guard !button.isHidden else { return }
      var current: UInt32? = id
      while let key = current {
        if snapshot.displayNone(key) { return }
        current = UInt32(exactly: snapshot.parent(key))
      }
    }
    if #available(iOS 17.4, *) {
      button.performPrimaryAction()
    } else if button.showsMenuAsPrimaryAction {
      _ = button.accessibilityActivate()
    } else {
      button.sendActions(for: .primaryActionTriggered)
    }
  }
}
