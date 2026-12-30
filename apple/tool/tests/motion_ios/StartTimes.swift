import UIKit

/// The wires fade a box from 0 to 1 in 400 ms and fill forwards only.
@MainActor func checkAnimationStart(
  _ session: SessionView, _ snap: Snapshot, _ running: String, _ paused: String
) {
  let id: UInt32 = 603
  let view = UIView(frame: CGRect(x: 0, y: 0, width: 80, height: 40))
  session.addSubview(view)
  session.views[id] = view
  snap.nodes[id] = ExactSceneNode(node: id, generation: 1, width: 80, height: 40)
  func show(_ wire: String, startingIn ms: Double) {
    let start = UInt32(truncatingIfNeeded: Int64(hostNow() + ms))
    snap.keyframeAnims[id] = ExactSceneKeyframeAnim(node: id, flags: 5, start: start)
    snap.keyframeWires[id] = Array(wire.utf8)
    session.syncMotionApply([id])
  }
  var animation: CAAnimation? { view.layer.animation(forKey: "exact.keyframe.0.opacity") }
  func begins(in seconds: Double, _ what: String) {
    guard let animation else { fatalError("\(what): no animation") }
    let left = animation.beginTime - view.layer.convertTime(CACurrentMediaTime(), from: nil)
    check(abs(left - seconds) < 0.05, "\(what): begins in \(left) s, not \(seconds)")
  }
  show(paused, startingIn: 60_000)
  check(animation == nil && view.alpha == 1, "mounted paused before the start shows \(view.alpha)")
  show(paused, startingIn: -200)
  check(
    animation == nil && abs(view.alpha - 0.5) < 0.125, "mounted paused midway shows \(view.alpha)")
  show(running, startingIn: -200)
  begins(in: -0.2, "a view that mounts late")
  let first = animation
  session.syncMotionApply([id])
  check(animation === first, "an update with the same start replaced the animation")
  show(running, startingIn: 60_000)
  begins(in: 60, "a later start")
  // Before its start, a paused animation without a backward fill leaves the box as it is.
  let start = snap.keyframeAnims[id]
  snap.keyframeWires[id] = Array(paused.utf8)
  session.syncMotionApply([id])
  check(animation == nil && view.alpha == 1, "a pause before the start shows \(view.alpha)")
  usleep(60_000)
  snap.keyframeWires[id] = Array(running.utf8)
  session.syncMotionApply([id])
  check(snap.keyframeAnims[id]?.start == start?.start, "the start moved")
  begins(in: 59.94, "an animation that goes on")
  show(running, startingIn: -60_000)
  check(animation == nil && view.alpha == 1, "an animation that is over shows \(view.alpha)")
  show(running, startingIn: -100)
  begins(in: -0.1, "a new start")
}
