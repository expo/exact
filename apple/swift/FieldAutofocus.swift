import UIKit

private final class AutofocusAttachment: UIView {
  var onAttach: (() -> Void)?

  override func didMoveToWindow() {
    super.didMoveToWindow()
    guard window != nil else { return }
    DispatchQueue.main.async { [weak self] in self?.onAttach?() }
  }
}

extension SessionView {
  func collectAutofocus(
    _ node: ExactSceneNode, replacing old: ExactSceneNode?, into ids: inout [UInt32]
  ) {
    if node.flags & SceneFlag.autofocus != 0, node.kind == SceneKind.field.rawValue,
      old?.generation != node.generation || old?.kind != node.kind
    {
      ids.append(node.node)
    }
  }

  func applyAutofocus(_ ids: [UInt32], owner: UnsafeMutableRawPointer) {
    guard !ids.isEmpty, session == owner else { return }
    cancelPendingAutofocus()
    guard let window, window.isKeyWindow,
      KeyboardHost.firstResponder(in: window) == nil
    else { return }
    for id in ids {
      if focusEditor(id) { return }
    }

    // A sheet can accept its scene before UIKit attaches the editor to its window.
    for id in ids {
      guard let field = views[id] as? any TextInputView, field.window == nil,
        let generation = snapshot?.node(id)?.generation
      else { continue }
      let attachment = AutofocusAttachment()
      attachment.isHidden = true
      attachment.onAttach = { [weak self, weak field, weak attachment] in
        guard let self, let field, let attachment, self.pendingAutofocus === attachment else {
          return
        }
        self.cancelPendingAutofocus()
        guard self.session == owner, self.views[id] === field,
          let node = self.snapshot?.node(id), node.generation == generation,
          node.flags & SceneFlag.autofocus != 0, let window = self.window,
          KeyboardHost.firstResponder(in: window) == nil
        else { return }
        self.focusEditor(id)
      }
      pendingAutofocus = attachment
      field.addSubview(attachment)
      return
    }
  }
}
