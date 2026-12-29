import UIKit

@available(iOS 18.0, *)
extension UIUpdateLink {
  /// Leave continuous updates off so an idle window stays idle.
  func observeCommits(_ record: @escaping (Double, Double, Bool) -> Void) {
    for phase in [
      UIUpdateActionPhase.afterCATransactionCommit, .afterLowLatencyCATransactionCommit,
    ] {
      let lowLatency = phase == .afterLowLatencyCATransactionCommit
      addAction(to: phase) { _, info in
        record(CACurrentMediaTime(), info.completionDeadlineTime, lowLatency)
      }
    }
    isEnabled = true
  }
}
