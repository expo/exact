#if EXACT_UPDATE_REFUSALS
  private typealias DeliveryReport = DeliveryHost.Snapshot
  extension DeliveryHost.Snapshot {
    fileprivate static let failed = DeliveryHost.Snapshot(status: .failed, refusal: ("", 0))
    fileprivate var code: ExactDeliveryStatus {
      var report = ExactDeliveryStatus()
      report.code = status.code
      report.sequence = refusal.1
      withUnsafeMutableBytes(of: &report.reason) { $0.copyBytes(from: refusal.0.utf8) }
      return report
    }
  }
#else
  private typealias DeliveryReport = DeliveryHost.CheckStatus
#endif

@MainActor
private func publishCheck(
  _ view: SessionView, _ status: DeliveryReport, _ sequence: UInt64, _ staged: Bool
) {
  guard let session = view.session else { return }
  if deliveryChecked(session, status.code, sequence, staged) {
    view.take()
  } else {
    view.refuse("Could not deliver the update check to exactDelivery()")
  }
}

@MainActor
func markDeliveryFirstPixel(_ view: SessionView) {
  guard let host = DeliveryHost.attached(to: view) else { return }
  observeDeliveryChecks(view, host)
  host.notifyFirstPixelAndScheduleHealth()
}

@MainActor
func observeDeliveryChecks(_ view: SessionView, _ host: DeliveryHost) {
  host.observeChecks(view) { [weak view, weak host] status, sequence, staged in
    guard let view, let host, DeliveryHost.attached(to: view) === host else { return }
    publishCheck(view, status, sequence, staged)
  }
}

@MainActor
func drainDeliveryChecks(_ view: SessionView) {
  guard let session = view.session, takeDeliveryCheck(session) else { return }
  if let host = DeliveryHost.attached(to: view) {
    host.checkForUpdate()
  } else {
    // A refused bootstrap can leave the embedded plan running without an updater.
    DispatchQueue.main.async { [weak view] in
      guard let view, DeliveryHost.attached(to: view) == nil else { return }
      publishCheck(view, .failed, 0, false)
    }
  }
}
