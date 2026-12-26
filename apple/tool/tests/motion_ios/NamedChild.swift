import UIKit

/// A dot in a card in a control shows the control's press.
@MainActor
func checkNamedChild(_ session: SessionView, _ snap: Snapshot) {
  let (control, card, dot): (UInt32, UInt32, UInt32) = (610, 611, 612)
  func mount(_ view: UIView, _ id: UInt32, in parent: UIView, _ parentId: Int64) {
    view.frame = CGRect(x: 0, y: 0, width: 40, height: 40)
    view.tag = Int(id)
    parent.addSubview(view)
    session.views[id] = view
    snap.nodes[id] = ExactSceneNode(node: id, generation: 1, width: 40, height: 40)
    snap.parents[id] = parentId
  }
  func press(_ id: UInt32, scale: Float, up: UInt32, _ also: UInt32 = 0) {
    snap.pressFeedback[id] = ExactScenePressFeedback(
      node: id, opacity: 0.5, scale: scale, bg_light: 0xff00_00ff, bg_dark: 0xff00_00ff,
      flags: MotionPressFlag.hasScale | also | up << MotionPressFlag.upShift)
  }
  let (first, box, inner) = (UIControl(), UIView(), UIView())
  mount(first, control, in: session, 1)
  mount(box, card, in: first, Int64(control))
  mount(inner, dot, in: box, Int64(card))
  snap.effects[dot] = ExactSceneEffect(node: dot, opacity: 0.8)
  snap.transforms[dot] = ExactSceneTransform(
    node: dot, tx: 3, ty: 0, tx_pct: 0, ty_pct: 0, tz: 0, scale: 0, scale_y: 0)
  let all =
    MotionPressFlag.hasOpacity | MotionPressFlag.opacityAbsolute | MotionPressFlag.hasBg
  press(dot, scale: 1, up: 2, all)
  session.syncMotionApply([dot])
  func shows(_ scale: CGFloat, _ alpha: CGFloat, _ when: String) {
    let t = inner.layer.transform
    check(
      abs(t.m11 - scale) < 0.001 && abs(t.m22 - scale) < 0.001 && abs(t.m41 - 3) < 0.001
        && abs(inner.alpha - alpha) < 0.001,
      "\(when): the dot shows \(t.m11) at \(t.m41), alpha \(inner.alpha)")
  }

  triggerEvent(first, .touchDown)
  shows(1, 0.5, "a held control")
  let red = inner.layer.backgroundColor?.components ?? []
  check(red == [1, 0, 0, 1], "a held control: the dot's fill is \(red)")
  check(CATransform3DIsIdentity(first.layer.transform), "the control took the dot's scale")
  let grow = inner.layer.animation(forKey: "exact.press.transform")
  check(grow?.duration == 0.12, "the dot jumped to its pressed scale")
  triggerEvent(first, .touchDragExit)
  shows(0, 0.8, "a finger that slid off")

  press(control, scale: 0.9, up: 0)
  session.syncMotionApply([control])
  triggerEvent(first, .touchDown)
  shows(1, 0.5, "a control with its own style")
  check(abs(first.layer.transform.m11 - 0.9) < 0.001, "the control kept still beside its dot")
  triggerEvent(first, .touchUpInside)
  snap.pressFeedback[control] = nil
  session.syncMotionApply([control])
  triggerEvent(first, .touchDown)
  shows(1, 0.5, "a control that lost its own style")

  // The dot is not in the revision that gives the control another view.
  let second = UIControl()
  mount(second, control, in: session, 1)
  second.addSubview(box)
  session.syncMotionApply([control])
  check(first.allTargets.isEmpty, "a replaced control kept its press targets")
  shows(0, 0.8, "a replaced control")
  triggerEvent(second, .touchDown)
  shows(1, 0.5, "the next view of the control")
  second.isEnabled = false
  session.syncMotionApply([control])
  shows(0, 0.8, "a control that is disabled while it is held")
  second.isEnabled = true

  snap.pressFeedback[dot] = nil
  session.syncMotionApply([dot])
  check(second.allTargets.isEmpty, "a control that names no child kept its press targets")
  for id in [dot, card, control] {
    session.retireMotion(id)
    session.views.removeValue(forKey: id)?.removeFromSuperview()
    snap.nodes[id] = nil
  }
}
