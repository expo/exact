import AppKit

struct ExactSceneSite { let grouped_edges: UInt32 }
enum SceneTable { case site }
struct Snapshot {
  var count = "128"
  func subtree(_ ids: [UInt32]) -> [UInt32] { count.isEmpty ? [1, 2] : [1, 2, 3] }
  func text(_ id: UInt32) -> String { id == 3 ? count : id == 2 ? "Notes about the garden" : "" }
  func name(_ id: UInt32) -> String {
    count.isEmpty ? "Notes about the garden" : "Notes about the garden " + count
  }
  func row(_ id: UInt32, _ table: SceneTable) -> ExactSceneSite? {
    id == 3 ? ExactSceneSite(grouped_edges: 1 << 11) : nil
  }
}
@MainActor private final class MacDataTable: NSObject, NSTableViewDataSource, NSTableViewDelegate {
  var work = (rowReads: 0, pageReads: 0)
  var rows = [Row]()
  func isSelected(_: UInt32, _: Snapshot) -> Bool { true }
  func numberOfRows(in tableView: NSTableView) -> Int { rows.count }
  func tableView(_ tableView: NSTableView, objectValueFor column: NSTableColumn?, row: Int) -> Any?
  {
    rows[row][column?.identifier.rawValue]
  }
  func check() {
    let window = NSWindow(
      contentRect: NSRect(x: 0, y: 0, width: 180, height: 100), styleMask: [.titled],
      backing: .buffered, defer: false)
    let table = NSTableView(frame: window.contentView!.bounds)
    for title in macTableIDs {
      let column = NSTableColumn(identifier: .init(title))
      column.width = 78
      table.addTableColumn(column)
    }
    window.contentView!.addSubview(table)
    table.dataSource = self
    table.delegate = self
    rows = [content(1, 1, Snapshot()), content(2, 1, Snapshot(count: ""))]
    table.reloadData()
    table.selectRowIndexes([0], byExtendingSelection: false)
    window.orderFront(nil)
    window.makeFirstResponder(table)
    window.display()
    // Cell-based tables expose row and cell proxies through the attribute API.
    func children(_ item: NSObject) -> [NSObject] {
      item.accessibilityAttributeValue(.children) as? [NSObject] ?? []
    }
    let values = children(table).prefix(2).map { row in
      children(row).compactMap { $0.accessibilityAttributeValue(.value) as? String }
    }
    precondition(
      values == [["Notes about the garden 128", ""], ["Notes about the garden", ""]], "\(values)")
    window.orderOut(nil)
  }
}

MainActor.assumeIsolated {
  _ = NSApplication.shared
  let owner = MacDataTable()
  owner.check()
}
