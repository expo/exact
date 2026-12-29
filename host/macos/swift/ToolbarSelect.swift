import AppKit

@MainActor func toolbarSelect(_ toolbar: MacToolbarHost, _ id: UInt32) -> NSPopUpButton? {
  guard let host = toolbar.host, let scene = host.snapshot, let node = scene.node(id),
    node.kind == SceneKind.select.rawValue
  else { return nil }
  let popup = ToolbarSelect(frame: .zero, pullsDown: false)
  popup.toolbar = toolbar
  popup.nodeId = id
  popup.generation = node.generation
  popup.autoenablesItems = false
  popup.target = popup
  popup.action = #selector(ToolbarSelect.choose)
  popup.setAccessibilityIdentifier(host.testIds[id] ?? "")
  popup.show(scene)
  return popup
}

@MainActor func refreshToolbarSelects(
  _ host: SessionView, _ scene: Snapshot, _ changed: Set<UInt32>?
) {
  for item in (host.routeSheets.front ?? host.window)?.toolbar?.items ?? [] {
    guard let popup = item.view as? ToolbarSelect, changed?.contains(popup.nodeId) != false else {
      continue
    }
    popup.show(scene)
  }
}

private final class ToolbarSelect: NSPopUpButton {
  weak var toolbar: MacToolbarHost?
  var nodeId: UInt32 = 0
  var generation: UInt32 = 0
  private var choices: [SceneSelectView.Choice] = []

  func show(_ scene: Snapshot) {
    SceneSelectView.updateChoices(scene, nodeId, self, &choices)
    setAccessibilityLabel(scene.name(nodeId))
    sizeToFit()
  }

  @objc func choose() {
    guard let host = toolbar?.accepting(self), let scene = host.snapshot,
      scene.acceptsTarget(nodeId, generation: generation)
    else { return }
    let index = indexOfSelectedItem
    // Only a published value moves the selection, even if the action sends no frame.
    show(scene)
    guard isEnabled, choices.indices.contains(index), choices[index].enabled else { return }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: nodeId, generation: generation)
    guard postAppText(host, target, choices[index].value, scene) else { return }
    activateNativeModules(host)
    host.take()
  }
}
