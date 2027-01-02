import UIKit

private let openMenuKey = NSObject()

/// Reports `toggle` of the menu that a page button opens. The menu stays the same until it closes,
/// even if the button names another one meanwhile.
@MainActor private func reportMenu(
  _ button: UIButton, _ host: SessionView?, _ control: UIControl?, open: Bool
) {
  let key = Unmanaged.passUnretained(openMenuKey).toOpaque()
  let held = objc_getAssociatedObject(button, key) as? MenuMount
  guard let host, let scene = host.snapshot, open == (held == nil) else { return }
  let shown =
    held
    ?? control.flatMap { UInt32(exactly: $0.tag) }.flatMap { menuTarget(scene, $0) }
    .flatMap { scene.node($0) }.map { MenuMount($0.node, $0.generation) }
  objc_setAssociatedObject(button, key, open ? shown : nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  guard let shown, scene.node(shown.node)?.generation == shown.generation,
    !scene.inert(shown.node), let target = scene.nativeTarget(shown.node)
  else { return }
  host.nativeInput(target, .toggle, value: open ? "closed,open" : "open,closed", reportError: false)
}

private final class MenuMount {
  let node: UInt32
  let generation: UInt32
  init(_ node: UInt32, _ generation: UInt32) { (self.node, self.generation) = (node, generation) }
}

extension SceneButton {
  override func contextMenuInteraction(
    _ interaction: UIContextMenuInteraction,
    willDisplayMenuFor configuration: UIContextMenuConfiguration,
    animator: UIContextMenuInteractionAnimating?
  ) {
    super.contextMenuInteraction(
      interaction, willDisplayMenuFor: configuration, animator: animator)
    reportMenu(self, host, self, open: true)
  }

  override func contextMenuInteraction(
    _ interaction: UIContextMenuInteraction, willEndFor configuration: UIContextMenuConfiguration,
    animator: UIContextMenuInteractionAnimating?
  ) {
    super.contextMenuInteraction(interaction, willEndFor: configuration, animator: animator)
    reportMenuEnd(self, host, self, animator)
  }
}

extension ControlMenuButton {
  override func contextMenuInteraction(
    _ interaction: UIContextMenuInteraction,
    willDisplayMenuFor configuration: UIContextMenuConfiguration,
    animator: UIContextMenuInteractionAnimating?
  ) {
    super.contextMenuInteraction(
      interaction, willDisplayMenuFor: configuration, animator: animator)
    reportMenu(self, host, control, open: true)
  }

  override func contextMenuInteraction(
    _ interaction: UIContextMenuInteraction, willEndFor configuration: UIContextMenuConfiguration,
    animator: UIContextMenuInteractionAnimating?
  ) {
    super.contextMenuInteraction(interaction, willEndFor: configuration, animator: animator)
    reportMenuEnd(self, host, control, animator)
  }
}

/// UIKit runs the chosen action while the menu leaves, and the action's `press` comes first.
@MainActor private func reportMenuEnd(
  _ button: UIButton, _ host: SessionView?, _ control: UIControl?,
  _ animator: UIContextMenuInteractionAnimating?
) {
  let report = { reportMenu(button, host, control, open: false) }
  if let animator { animator.addCompletion(report) } else { report() }
}
