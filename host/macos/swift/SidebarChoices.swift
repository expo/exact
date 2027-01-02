import AppKit

private final class SidebarChoices: MacAlertPresentation {
  var controls: [NSButton] = []
  override var buttons: [NSButton] { controls }
}

private final class SidebarChoice: NSButton {
  weak var dialogs: MacDialogHost?
  weak var choices: SidebarChoices?

  @MainActor @objc func picked() {
    guard let choices else { return }
    // The engine press must reach the action without pressing its native button again.
    choices.controls.removeAll()
    let value = NSApplication.ModalResponse.alertFirstButtonReturn.rawValue + tag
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
  let list = NSStackView()
  list.orientation = .vertical
  list.edgeInsets = NSEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
  for label in [spec.title, spec.message] where !label.isEmpty {
    list.addArrangedSubview(NSTextField(labelWithString: label))
  }
  for (index, action) in choices.actions.enumerated() {
    let button = SidebarChoice(
      title: action.title, target: nil, action: #selector(SidebarChoice.picked))
    button.target = button
    button.isEnabled = action.enabled
    button.hasDestructiveAction = action.style == 2
    if action.preferred { button.keyEquivalent = "\r" }
    if action.style == 1 { button.keyEquivalent = "\u{1b}" }
    button.dialogs = dialogs
    button.choices = choices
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
        dialogs?.requestCloseDialog(id)
      })
  else { return nil }
  opening.detach = { [weak dialogs] in dialogs?.nativePopovers.close(id) }
  return choices
}
