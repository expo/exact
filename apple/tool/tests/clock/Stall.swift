import UIKit

let exactModule: ExactModule.Type = StallModule.self

final class StallModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [
      "test-stall": ExactNativeFactory(for: StallModule.self) { _, _, events in
        Stall(events: events)
      }
    ]
  }
}

final class Stall: ExactNativeInstance {
  private let square = UIView()
  private lazy var link = UIUpdateLink(view: square)
  override var view: UIView { square }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    var updates = 0
    var block = false
    link.addAction(to: .beforeCATransactionCommit) { _, _ in
      updates += 1
      if block {
        block = false
        Thread.sleep(forTimeInterval: 0.1)
      }
    }
    link.isEnabled = true
    // Wait for launch to settle, then change just the square in the late update.
    func settle() {
      let start = updates
      events.message("Read")
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
        guard let self else { return }
        guard start == updates else { return settle() }
        block = true
        square.backgroundColor = .red
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
          guard updates == start + 1 else {
            return events.message("Stall updates \(updates - start)")
          }
          // Keep the sample off screen until the idle interval ends.
          events.message("Read")
          DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            events.message("Idle \(updates - start - 1)")
          }
        }
      }
    }
    DispatchQueue.main.async { settle() }
  }
}
