import UIKit

final class FieldChecks {
  weak var host: SessionView?
  var stage = 0, comparisons = 0, failures: [String] = []
  weak var firstWord: UIView?
  weak var firstDefinition: UIView?
  init(_ host: SessionView) {
    self.host = host
    DispatchQueue.main.async { self.next() }
  }

  @MainActor func expect(_ name: String, _ ready: () -> Bool) async {
    let deadline = Date().addingTimeInterval(5)
    while host!.acknowledgement != nil || host!.postedRuns != 0 || !ready() {
      guard Date() < deadline else {
        let labels = host!.views.values.compactMap { ($0 as? UILabel)?.text }
        return failures.append("\(name): \(labels)")
      }
      try? await Task.sleep(nanoseconds: 20_000_000)
    }
    comparisons += 1
  }

  @MainActor func press(_ label: String) {
    host!.press(
      host!.views.values.compactMap { $0 as? UIButton }.first {
        ($0.accessibilityLabel ?? $0.currentTitle) == label
      }!)
  }

  func finish() {
    let row: [String: Any] = ["failures": failures, "comparisons": comparisons]
    let path = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("fields.json")
    try! JSONSerialization.data(withJSONObject: row).write(to: path, options: .atomic)
  }
}
