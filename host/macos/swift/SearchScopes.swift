import AppKit

final class MacSearchScopes: NSSegmentedControl, MacFormControl {
  private weak var host: SessionView?
  private(set) var nodeId: UInt32 = 0
  private var generation: UInt32 = 0

  func resetForRecycle(newId: UInt32) {
    nodeId = newId
    host = nil
  }

  func configure(
    _ host: SessionView, _ id: UInt32, _ scene: Snapshot, _ disabled: Bool, _ label: String,
    _ testId: String?
  ) {
    self.host = host
    nodeId = id
    generation = scene.node(id)?.generation ?? 0
    let options = scene.children(id)
    let selected = scene.text(id)
    if segmentCount != options.count { segmentCount = options.count }
    for (index, child) in options.enumerated() {
      setLabel(scene.text(child), forSegment: index)
    }
    selectedSegment = options.firstIndex { scene.name($0).utf8.elementsEqual(selected.utf8) } ?? 0
    setAccessibilityLabel(label)
    setAccessibilityIdentifier(testId ?? "")
    isEnabled = !disabled
    target = self
    action = #selector(choose)
  }

  @objc private func choose() {
    guard isEnabled, let host, let window, window === macInputWindow(host),
      let scene = host.snapshot, scene.acceptsTarget(nodeId, generation: generation)
    else { return }
    let options = scene.children(nodeId)
    guard options.indices.contains(selectedSegment) else { return }
    let value = scene.name(options[selectedSegment])
    guard !scene.text(nodeId).utf8.elementsEqual(value.utf8), let session = host.session else {
      return
    }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: nodeId, generation: generation)
    if postAppText(session, target, value, scene) { host.take() }
  }
}
