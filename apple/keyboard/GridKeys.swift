import UIKit

extension Snapshot {
  fileprivate func gridOwner(_ id: UInt32) -> UInt32? {
    for ancestor in focusPath(id) {
      switch role(ancestor) {
      case .grid: return ancestor
      case .toolbar, .tablist, .radiogroup, .menu, .dialog: return nil
      default: continue
      }
    }
    return nil
  }
}

@MainActor func bindGrid(_ host: SessionView, _ node: ExactSceneNode) {
  guard let scene = host.snapshot, let control = host.views[node.node] as? UIControl,
    scene.controlStop(node.node) != nil
  else { return }
  var selected = false
  var cell = false
  var row = false
  if let group = scene.gridOwner(node.node) {
    for id in scene.focusPath(node.node).prefix(while: { $0 != group }) {
      let authored: ExactSceneAuthored? = scene.row(id, .authored)
      if (authored?.state ?? 0) & SceneState.selected != 0 { selected = true }
      switch scene.role(id) {
      case .gridcell, .rowheader, .columnheader: cell = true
      case .row: row = cell
      default: break
      }
    }
    if row {
      control.focusGroupIdentifier = "exact.\(ObjectIdentifier(host)).\(group)"
      control.focusGroupPriority = selected ? .prioritized : .ignored
      return
    }
  }
  if control.focusGroupIdentifier?.hasPrefix("exact.") == true {
    control.focusGroupIdentifier = nil
    control.focusGroupPriority = .ignored
  }
}

/// Use the window coordinates of cells, including layout rows with no view of their own.
@MainActor func focusGrid(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> FocusGroup? {
  guard let root = scene.gridOwner(id) else { return nil }
  var group = FocusGroup(id: root, grid: true)
  func visit(_ id: UInt32, row: Int?, cell: Int?) -> Bool {
    guard let node = scene.node(id) else { return true }
    let role = scene.role(id)
    if id != root && [.grid, .toolbar, .tablist, .radiogroup, .menu, .dialog].contains(role) {
      return true
    }
    if node.kind != SceneKind.field.rawValue,
      node.flags & (SceneFlag.fieldKey | SceneFlag.keyCapture) != 0
    {
      return false
    }
    var (row, cell) = (row, cell)
    if role == .row {
      (row, cell) = (group.rows.count, nil)
      group.rows.append([])
    }
    if let row {
      if cell == nil, [.gridcell, .rowheader, .columnheader].contains(role),
        let (parent, rect) = host.placement(id)
      {
        let frame = parent.convert(rect, to: nil)
        cell = group.rows[row].count
        group.rows[row].append(FocusGroupCell(sides: frame.minX...frame.maxX))
      }
      if let cell, let stop = scene.controlStop(id), host.focusView(stop, scene) != nil {
        group.rows[row][cell].stops.append(stop)
      }
    }
    return scene.children(id).allSatisfy { visit($0, row: row, cell: cell) }
  }
  guard visit(root, row: nil, cell: nil), group.stops.contains(where: { $0.id == id })
  else { return nil }
  return group
}

extension SessionView {
  override var keyCommands: [UIKeyCommand]? { gridCommands ?? super.keyCommands }

  var gridCommands: [UIKeyCommand]? {
    guard let scene = snapshot, let stop = focusedControl(scene),
      focusGrid(self, scene, stop.id) != nil
    else { return nil }
    let arrows = [
      UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow,
      UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow,
    ]
    let ends = [UIKeyCommand.inputHome, UIKeyCommand.inputEnd]
    func command(_ input: String, _ modifiers: UIKeyModifierFlags) -> UIKeyCommand {
      let key = UIKeyCommand(input: input, modifierFlags: modifiers, action: #selector(moveGrid))
      key.wantsPriorityOverSystemBehavior = true
      key.allowsAutomaticMirroring = false
      return key
    }
    return (arrows + ends).map { command($0, []) } + ends.map { command($0, .control) }
  }

  @objc func moveGrid(_ key: UIKeyCommand) {
    guard let scene = snapshot, let stop = focusedControl(scene),
      let group = focusGrid(self, scene, stop.id), let at = group.around(stop)
    else { return }
    let rtl = (scene.node(group.id)?.flags ?? 0) & SceneFlag.layoutRtl != 0
    let next: FocusStop?
    switch key.input {
    case UIKeyCommand.inputLeftArrow: next = (rtl ? at.after : at.before).first
    case UIKeyCommand.inputRightArrow: next = (rtl ? at.before : at.after).first
    case UIKeyCommand.inputUpArrow: next = at.up.first
    case UIKeyCommand.inputDownArrow: next = at.down.first
    case UIKeyCommand.inputHome:
      next = key.modifierFlags == .control ? group.stops.first : at.before.last
    case UIKeyCommand.inputEnd:
      next = key.modifierFlags == .control ? group.stops.last : at.after.last
    default: return
    }
    if let next { focusControl(next) }
  }
}
