import Metal
import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    let host = sessionView!
    let limit = Date().addingTimeInterval(8)
    while !host.testIds.values.contains("note") {
      precondition(Date() < limit)
      RunLoop.main.run(mode: .default, before: limit)
    }
    let id = host.testIds.first { $0.value == "note" }!.key
    let layer = host.views[id]!.layer!
    let zero =
      layer.convertTime(CACurrentMediaTime(), from: nil)
      - (macHostNowMs() - macAnimationOrigin(host.session!)) / 1000
    let device = MTLCreateSystemDefaultDevice()!
    drawKeyframes(layer, zero, [59.5, 60, 60.5], device, side: 320, at: CGPoint(x: 160, y: 20)) {
      i, ink in
      abs(ink.minX - CGFloat([260, 160, 60][i])) <= 2
    }
  }
}
