import UIKit

@MainActor func swipePercent(_ session: SessionView, _ id: UInt32, _ x: Double) -> Double {
  guard let raw = GestureSessionHost.installed(session)?.raw else { return 0 }
  return exact_gesture_swipe_percent(raw, UInt64(id), x)
}

@MainActor func followDragTimeline(_ session: SessionView?, _ node: UInt64, _ offset: CGPoint) {
  guard let session, let id = UInt32(exactly: node), let host = MotionHost.attached(to: session)
  else { return }
  withoutMotionActions { host.timelines.follow(id, offset, host, session) }
}
