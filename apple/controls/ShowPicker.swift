import UIKit

@inline(__always) private func isSystemPicker(_: some UIView, _: UIView) -> Bool { false }

@MainActor private func openFilePicker<T>(_: T) -> UIViewController? { nil }

func hiddenPicker(_ scene: Snapshot, _ id: UInt32) -> Bool {
  scene.node(id)?.kind == SceneKind.file.rawValue && scene.displayNone(id)
}

extension SessionView {
  func showPicker(_ batch: ArraySlice<(UInt32, UInt32)>) {
    guard batch.count == 3 else { return }
    let id = batch[batch.startIndex].1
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
    if node.kind == SceneKind.file.rawValue {
      guard let picker = openFilePicker(button) else { return }
      let opener = batch[batch.startIndex + 1].1
      let generation = batch[batch.startIndex + 2].1
      let focus = PickerFocus(self, opener, generation)
      objc_setAssociatedObject(picker, PickerFocus.key, focus, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      return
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

@MainActor private final class PickerFocus {
  static let key = unsafeBitCast(PickerFocus.self, to: UnsafeRawPointer.self)
  private weak var host: SessionView?
  private let id: UInt32
  private let generation: UInt32

  init(_ host: SessionView, _ id: UInt32, _ generation: UInt32) {
    self.host = host
    self.id = id
    self.generation = generation
  }

  func restore() {
    guard let host, let snapshot = host.snapshot, !snapshot.inert(id),
      snapshot.acceptsTarget(id, generation: generation),
      let button = host.views[id], button.window != nil, !button.isHidden,
      button.isUserInteractionEnabled, (button as? UIControl)?.isEnabled != false
    else { return }
    if button.canBecomeFocused, let system = UIFocusSystem.focusSystem(for: button) {
      system.requestFocusUpdate(to: button)
      system.updateFocusIfNeeded()
    }
    UIAccessibility.post(notification: .layoutChanged, argument: button)
  }
}

@MainActor func restorePickerFocus(_ picker: UIViewController) {
  guard let focus = objc_getAssociatedObject(picker, PickerFocus.key) as? PickerFocus else {
    return
  }
  // The delegate can run before UIKit starts dismissing Files.
  DispatchQueue.main.async {
    if let transition = picker.transitionCoordinator,
      transition.animate(alongsideTransition: nil, completion: { _ in focus.restore() })
    {
      return
    }
    focus.restore()
  }
}
