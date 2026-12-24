import AppKit

struct MacAlertSuppression {
  private var target: ExactSceneTarget?
  private var button: NSButton?

  mutating func mount(_ alert: NSAlert, _ dialog: UInt32, _ scene: Snapshot) {
    guard
      let id = scene.children(dialog).first(where: {
        scene.node($0)?.kind == SceneKind.checkbox.rawValue
      }), let node = scene.node(id)
    else { return }
    alert.showsSuppressionButton = true
    let row: ExactSceneFormControl? = scene.row(id, .formcontrol)
    target = scene.dialogTarget(id)
    button = alert.suppressionButton
    button?.title = scene.name(id)
    button?.state = scene.formChecked(id, flags: row?.flags ?? 0) ? .on : .off
    button?.isEnabled = node.flags & SceneFlag.disabled == 0 && !scene.inert(id)
  }

  func missing(_ dialog: UInt32, _ scene: Snapshot) -> Bool {
    guard let target else { return false }
    return scene.node(target.node)?.generation != target.generation
      || scene.parent(target.node) != Int64(dialog)
  }

  // Read AppKit's final state in the response, before the action enters the same input queue.
  func commit(_ host: SessionView) -> Bool {
    guard let target else { return true }
    guard let button, let scene = host.snapshot, !host.retired,
      scene.node(target.node)?.generation == target.generation
    else { return false }
    let checked = button.state == .on
    let row: ExactSceneFormControl? = scene.row(target.node, .formcontrol)
    if checked == scene.formChecked(target.node, flags: row?.flags ?? 0) { return true }
    guard button.isEnabled, scene.acceptsTarget(target.node, generation: target.generation) else {
      return false
    }
    return postMacControlValue(host: host, nodeId: target.node, value: String(checked))
  }
}
