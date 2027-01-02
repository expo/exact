import AppKit

private final class SidebarChoices: MacAlertPresentation {
  var controls: [NSButton] = []
  override var buttons: [NSButton] { controls }
  override var window: NSWindow? { controls.first?.window }
}

private final class SidebarChoiceList: NSStackView, NSPopoverDelegate {
  weak var dialogs: MacDialogHost?
  weak var choices: SidebarChoices?

  // Keep the popover on screen until the engine accepts the close request.
  func popoverShouldClose(_ popover: NSPopover) -> Bool {
    guard let dialogs, let choices, dialogs.ownsAlert(choices) else { return true }
    DispatchQueue.main.async { [weak dialogs, weak choices] in
      guard let dialogs, let choices, dialogs.ownsAlert(choices) else { return }
      dialogs.requestCloseDialog(choices.target.node)
    }
    return false
  }

  func popoverDidClose(_ notification: Notification) {
    dialogs?.nativePopovers.popoverDidClose(notification)
  }

  @MainActor @objc func picked(_ sender: NSButton) {
    guard let choices else { return }
    // The engine press must reach the action without pressing its native button again.
    choices.controls.removeAll()
    let value = NSApplication.ModalResponse.alertFirstButtonReturn.rawValue + sender.tag
    dialogs?.finishAlert(choices, NSApplication.ModalResponse(rawValue: value))
  }
}

func sidebarChoices(
  _ dialogs: MacDialogHost, _ host: SessionView, _ scene: Snapshot, _ invoker: UInt32?,
  _ spec: MacDialogSpec, _ target: ExactSceneTarget, _ opening: MacDialogOpening
) -> MacAlertPresentation? {
  guard !dialogs.background, spec.kind == 2, let invoker, let row = host.views[invoker],
    !spec.actions.isEmpty
  else {
    return nil
  }
  let ancestors = sequence(first: invoker, next: { UInt32(exactly: scene.parent($0)) })
  guard MainActor.assumeIsolated({ ancestors.contains { host.sidebarLists.column($0) != nil } })
  else { return nil }

  let choices = SidebarChoices(target: target, actions: spec.actions)
  let list = SidebarChoiceList()
  list.dialogs = dialogs
  list.choices = choices
  list.orientation = .vertical
  list.edgeInsets = NSEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
  for label in [spec.title, spec.message] where !label.isEmpty {
    list.addArrangedSubview(NSTextField(labelWithString: label))
  }
  for (index, action) in choices.actions.enumerated() {
    let button = NSButton(
      title: action.title, target: list, action: #selector(SidebarChoiceList.picked(_:)))
    button.isEnabled = action.enabled
    button.hasDestructiveAction = action.style == 2
    if action.preferred { button.keyEquivalent = "\r" }
    if action.style == 1 { button.keyEquivalent = "\u{1b}" }
    button.tag = index
    choices.controls.append(button)
    list.addArrangedSubview(button)
  }
  list.setFrameSize(list.fittingSize)
  let id = target.node
  guard
    dialogs.nativePopovers.show(
      id, host: host, content: list, anchor: (row, row.bounds), item: nil,
      edge: .maxY, transient: spec.closedBy != 0,
      onClose: { [weak dialogs] id, _ in
        // AppKit can force the popover closed with its window.
        dialogs?.dismissDialog(id, notifyClose: true)
      })
  else { return nil }
  dialogs.nativePopovers.panel(id)?.delegate = list
  opening.detach = { [weak dialogs] in dialogs?.nativePopovers.close(id) }
  return choices
}
