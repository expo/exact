import AppKit
@_spi(FrameHealth) import ExactAppModules

@MainActor func beginMacFrameHealth(_ host: SessionView) -> (NSWindow?, Double) {
  (host.window, CACurrentMediaTime())
}

@MainActor func commitMacFrameHealth(_ host: SessionView, _ start: (NSWindow?, Double)) {
  CATransaction.commit()
  let finished = CACurrentMediaTime()
  if let window = start.0 {
    ExactFrameHealth.record(in: window, started: start.1, finished: finished)
  }
}
