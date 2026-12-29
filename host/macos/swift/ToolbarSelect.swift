import AppKit

@MainActor func toolbarSelect(_ toolbar: MacToolbarHost, _ item: NSToolbarItem, _ id: UInt32)
  -> Bool
{
  guard let host = toolbar.host, let scene = host.snapshot, let node = scene.node(id),
    node.kind == SceneKind.select.rawValue
  else { return false }
  let popup = ToolbarSelect(frame: .zero, pullsDown: false)
  popup.toolbar = toolbar
  popup.nodeId = id
  popup.generation = node.generation
  popup.autoenablesItems = false
  popup.target = popup
  popup.action = #selector(ToolbarSelect.choose)
  popup.setAccessibilityIdentifier(host.testIds[id] ?? "")
  item.view = popup
  popup.show(scene, in: item)
  return true
}

@MainActor func refreshToolbarSelects(
  _ window: NSWindow, _ scene: Snapshot, _ changed: Set<UInt32>?
) {
  for item in window.toolbar?.items ?? [] {
    guard let popup = item.view as? ToolbarSelect, popup.revision != scene.header.revision else {
      continue
    }
    if macosHasTestIdentifiers, let host = popup.toolbar?.host {
      let identifier = host.testIds[popup.nodeId] ?? ""
      if popup.accessibilityIdentifier() != identifier {
        popup.setAccessibilityIdentifier(identifier)
      }
    }
    if changed?.contains(popup.nodeId) != false { popup.show(scene, in: item) }
  }
}

private final class ToolbarSelect: NSPopUpButton {
  weak var toolbar: MacToolbarHost?
  var nodeId: UInt32 = 0
  var generation: UInt32 = 0
  var revision: UInt64 = 0
  private var choices: [SceneSelectView.Choice] = []

  private let entry = NSMenuItem()

  func show(_ scene: Snapshot, in item: NSToolbarItem) {
    guard let spec = toolbar?.items.first(where: { $0.nodeId == nodeId }) else { return }
    revision = scene.header.revision
    SceneSelectView.updateChoices(scene, nodeId, self, &choices)
    let label = scene.name(nodeId)
    setAccessibilityLabel(label)
    item.label = label
    item.toolTip = spec.toolTip ?? label
    item.isEnabled = spec.enabled && !choices.isEmpty
    isEnabled = item.isEnabled
    sizeToFit()

    // AppKit disables the default overflow entry of an item with a custom view.
    let menu = NSMenu(title: label)
    menu.autoenablesItems = false
    for (index, option) in itemArray.enumerated() {
      let choice = option.copy() as! NSMenuItem
      choice.target = self
      choice.action = #selector(chooseOverflow)
      choice.tag = index
      choice.state = index == indexOfSelectedItem ? .on : .off
      choice.isEnabled = isEnabled && option.isEnabled
      menu.addItem(choice)
    }
    entry.title = label
    entry.isEnabled = isEnabled
    entry.submenu = menu
    item.menuFormRepresentation = entry
  }

  @objc private func chooseOverflow(_ sender: NSMenuItem) {
    guard sender.menu === entry.submenu else { return }
    pick(sender.tag)
  }

  @objc func choose() { pick(indexOfSelectedItem) }

  private func pick(_ index: Int) {
    guard let host = toolbar?.accepting(self), let scene = host.snapshot,
      scene.acceptsTarget(nodeId, generation: generation)
    else { return }
    // Only a published value moves the selection, even if the action sends no frame.
    SceneSelectView.updateChoices(scene, nodeId, self, &choices)
    guard isEnabled, choices.indices.contains(index), choices[index].enabled else { return }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: nodeId, generation: generation)
    guard postAppText(host, target, choices[index].value, scene) else { return }
    activateNativeModules(host)
    host.take()
  }
}
