import UIKit

/// Formats Markdown through UIKit's editor and the engine of the app.
@MainActor final class FormatProbe {
  private weak var host: SessionView?
  private var failures: [String] = []

  init(_ host: SessionView) {
    self.host = host
    // The checks turn the run loop themselves, which a block of the main queue cannot.
    Timer.scheduledTimer(withTimeInterval: 0.5, repeats: false) { _ in
      MainActor.assumeIsolated {
        self.run()
        self.report()
      }
    }
  }

  private func find(_ name: String, _ index: Int = 0) -> UIView? {
    let found = host?.views.filter { $0.value.accessibilityIdentifier == name } ?? [:]
    let ids = found.keys.sorted()
    return ids.indices.contains(index) ? found[ids[index]] : nil
  }

  private var area: UITextView { find("draft") as? UITextView ?? UITextView() }

  var isOpen: Bool { find("draft")?.window?.isKeyWindow == true }
  var isEditing: Bool { area.isFirstResponder }
  var isComposing: Bool { area.markedTextRange != nil }
  var source: String { area.text }
  var selection: NSRange {
    get { area.selectedRange }
    set { area.selectedRange = newValue }
  }

  func isFocused(_ name: String) -> Bool { find(name)?.isFirstResponder == true }
  func focus() { _ = area.becomeFirstResponder() }
  func leave() { _ = area.resignFirstResponder() }
  func undo() { area.undoManager?.undo() }
  func finish(_ text: String) { area.insertText(text) }

  func mark(_ text: String) {
    area.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0))
  }

  func press(_ name: String, _ index: Int = 0) {
    (find(name, index) as? UIControl)?.sendActions(for: .touchUpInside)
  }

  func text(_ name: String, _ index: Int = 0) -> String {
    find(name, index).flatMap { host?.snapshot?.text(UInt32($0.tag)) } ?? ""
  }

  func fail(_ step: String) { failures.append(step) }

  private func report() {
    let path = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("formats.json")
    try! JSONSerialization.data(withJSONObject: ["failures": failures]).write(
      to: path, options: .atomic)
  }
}
