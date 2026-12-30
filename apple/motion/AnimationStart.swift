import QuartzCore

/// When the animations of `row` start, on Core Animation's clock. The row counts the uptime of
/// `hostNow()` in milliseconds that wrap, and the signed difference reaches 24 days either way.
func animationStart(_ row: ExactSceneKeyframeAnim) -> CFTimeInterval? {
  guard row.flags & MotionAnimFlag.hasStart != 0 else { return nil }
  let now = UInt32(truncatingIfNeeded: Int64(hostNow()))
  return CACurrentMediaTime() + Double(Int32(bitPattern: row.start &- now)) / 1000
}
