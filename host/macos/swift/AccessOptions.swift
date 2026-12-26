import AppKit

/// The row of advice without the other spoken names, which follow it after U+0001.
func macAdvice(_ snapshot: Snapshot, _ id: UInt32) -> String {
  let row = snapshot.sideText(id, .advisorytitle)
  return row.firstIndex(of: "\u{1}").map { String(row[..<$0]) } ?? row
}

/// Gives Voice Control the names an author wrote, on each object that stands for the control.
@MainActor func applyMacInputLabels(_ control: NSView, _ snapshot: Snapshot, _ id: UInt32) {
  guard #available(macOS 14, *) else { return }
  let row = snapshot.sideText(id, .advisorytitle)
  let names = row.firstIndex(of: "\u{1}").map {
    row[row.index(after: $0)...].split(separator: "\n").compactMap(\.removingPercentEncoding)
  }
  let cell: (any NSAccessibilityProtocol)? = (control as? NSControl)?.cell
  for element in [control, cell].compactMap({ $0 })
  where element.accessibilityUserInputLabels() ?? [] != names ?? [] {
    element.setAccessibilityUserInputLabels(names)
  }
}
