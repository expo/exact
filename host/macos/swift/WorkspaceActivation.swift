final class MacWorkspaceTable: NSTableView {
  fileprivate var pressedRow: (UInt32, UInt32)?

  override func mouseDown(with event: NSEvent) {
    let index = row(at: convert(event.locationInWindow, from: nil))
    let target = (delegate as? MacDataTable)?.target(at: index)
    // Selection can move another row under the pointer before the second mouse-down.
    if event.clickCount == 2, let first = pressedRow {
      guard let target, target == first else {
        pressedRow = nil
        return
      }
    }
    pressedRow = target
    super.mouseDown(with: event)
  }
}

extension MacDataTable {
  func installActivation() {
    table.target = self
    table.doubleAction = #selector(activateRow)
  }

  fileprivate func target(at index: Int) -> (UInt32, UInt32)? {
    guard !applying, rows.indices.contains(index) else { return nil }
    return (rows[index].id, rows[index].generation)
  }

  @objc private func activateRow() {
    guard let pressed = table.pressedRow, let current = target(at: table.clickedRow),
      current == pressed
    else { return }
    host?.postDoubleClick(current.0, generation: current.1)
  }
}
