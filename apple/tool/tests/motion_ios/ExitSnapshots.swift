import UIKit

// Stand in for a frame already presented, even when the probe has no display server.
final class PresentedLayer: CALayer {
  var displayed = true
  override func presentation() -> Self? { displayed ? self : nil }
}

final class ExitView: UIView {
  override class var layerClass: AnyClass { PresentedLayer.self }
  var complete = true
  var captures = 0

  override func drawHierarchy(in rect: CGRect, afterScreenUpdates updates: Bool) -> Bool {
    check(!updates && rect == bounds, "exit must use the last displayed frame")
    captures += 1
    UIColor.green.withAlphaComponent(0.5).setFill()
    UIRectFillUsingBlendMode(rect, .normal)
    return complete
  }
}

@MainActor
func checkExitSnapshots(
  _ session: SessionView, _ snap: Snapshot, _ exitWire: String, _ exitBgWire: String
) {
  let phone = CGSize(width: 420, height: 912)
  for size in [phone, CGSize(width: phone.height, height: phone.width)] {
    let scale = MotionHost.exitScale(size, in: size, displayScale: 3)
    check(scale == 3, "a 1260 by 2736 exit must keep native text in either orientation")
  }
  let card = CGSize(width: 300, height: 160)
  check(MotionHost.exitScale(card, in: phone, displayScale: 3) == 3, "small exit scale")
  let giant = CGSize(width: 390, height: 10000)
  let square = CGSize(width: 1024, height: 1024)
  let strip = CGSize(width: 1, height: 2000)
  let overflow = CGSize(width: 320, height: 1000)
  for (size, window) in [(giant, phone), (square, square), (strip, strip), (overflow, phone)] {
    let scale = MotionHost.exitScale(size, in: window, displayScale: 3)
    check(scale == 2048 / max(size.width, size.height), "oversized exit escaped the edge limit")
  }

  // A failed capture may have drawn partial pixels. Repaint the backing only once.
  var modes = ["shown", "partial", "alpha", "fill", "plain", "new"]
  if #available(iOS 26.0, *) {
    modes += ["edge", "edgeTop", "edgePartial", "edgeHard", "edgeSoft", "hidden", "automatic"]
  }
  for (index, mode) in modes.enumerated() {
    let edge = mode.hasPrefix("edge")
    let scroller = edge || mode == "hidden" || mode == "automatic"
    let id = UInt32(index + 401)
    let scrollID = id + 100
    let wire = mode == "fill" ? exitBgWire : exitWire
    let view = ExitView(frame: CGRect(x: 0, y: 0, width: 16, height: 16))
    (view.layer as! PresentedLayer).displayed = mode != "new"
    view.complete = mode != "partial" && mode != "edgePartial"
    view.alpha = mode == "alpha" ? 0.5 : 1
    if mode != "fill" { view.backgroundColor = UIColor.red.withAlphaComponent(0.25) }
    let child = UIView(frame: view.bounds)
    view.addSubview(child)
    let shade = CALayer()
    shade.frame = child.bounds
    shade.shadowOpacity = mode == "plain" || scroller ? 0 : 1
    child.layer.addSublayer(shade)
    if #available(iOS 26.0, *), scroller {
      child.frame.size.height = 2
      let scroll = UIScrollView(frame: CGRect(x: 0, y: 0, width: 16, height: 6))
      scroll.contentInsetAdjustmentBehavior = .never
      scroll.contentSize = CGSize(width: 16, height: 32)
      scroll.contentOffset.y = mode == "edgeTop" ? 0 : 12
      view.insertSubview(scroll, belowSubview: child)
      switch mode {
      case "edgeSoft": snap.edges[scrollID] = ExactSceneScrollEdge(soft: 4)
      case "edgeHard": snap.edges[scrollID] = ExactSceneScrollEdge(hard: 1)
      case "hidden": snap.edges[scrollID] = ExactSceneScrollEdge(hard: 1, hidden: 1)
      case "automatic": break
      default:
        // The title owns the interaction. Its sibling scrolls beneath it.
        scroll.topEdgeEffect.isHidden = mode == "edgeTop"
        let interaction = UIScrollEdgeElementContainerInteraction()
        interaction.scrollView = scroll
        interaction.edge = .top
        child.addInteraction(interaction)
      }
      session.views[scrollID] = scroll
      ScrollEdgeHost.sync(scrollID, on: session)
    }
    let paint = CALayer()
    paint.frame = view.frame
    paint.backgroundColor = UIColor.blue.withAlphaComponent(0.5).cgColor
    session.layer.addSublayer(paint)
    session.addSubview(view)
    session.views[id] = view
    session.layers[id] = paint
    snap.nodes[id] = ExactSceneNode(node: id, generation: 1, width: 16, height: 16)
    snap.keyframeAnims[id] = ExactSceneKeyframeAnim(node: id, flags: 2)
    snap.keyframeWires[id] = Array(wire.utf8)
    session.syncMotionApply([id])
    snap.nodes.removeValue(forKey: id)
    session.prepareExitMotion(id)
    let captures = mode == "shown" || mode == "partial" || edge ? 1 : 0
    check(view.captures == captures, "unexpected displayed capture count for \(mode)")
    let ghost = session.layer.sublayers!.last!
    let pixel = centerPixelRGBA(ghost.contents as! CGImage)
    if mode == "fill" {
      check(pixel.3 == 0 && ghost.backgroundColor != nil, "animated fill baked into exit")
    } else if captures == 1 && view.complete {
      check(
        pixel.1 > 100 && pixel.2 > 40 && (185...198).contains(pixel.3),
        "displayed pixels must composite over paint, got \(pixel)")
    } else {
      check(
        pixel.0 > 45 && pixel.1 < 10 && pixel.2 > 75 && (154...166).contains(pixel.3),
        "fallback must paint the view and its backing exactly once, got \(pixel)")
    }
    session.retireMotion(id)
    if scroller {
      ScrollEdgeHost.detach(from: session)
      snap.edges[scrollID] = nil
      session.views[scrollID] = nil
    }
  }
  checkReleasedTap(session, exitWire)
}

@MainActor
private func checkReleasedTap(_ parent: SessionView, _ wire: String) {
  final class Button: UIControl {
    override class var layerClass: AnyClass { PresentedLayer.self }
  }
  let modes = [
    "tap", "held", "quick", "cancel", "tapThenCancel", "cancelThenTap",
    "translucent", "offset", "covered", "moving", "rebound",
  ]
  for mode in modes {
    let session = SessionView(frame: parent.bounds)
    let snap = Snapshot()
    session.snapshot = snap
    parent.addSubview(session)
    defer {
      MotionHost.detach(from: session)
      session.removeFromSuperview()
    }
    let (root, id): (UInt32, UInt32) = (1, 2)
    let view = ExitView(frame: CGRect(x: 0, y: 0, width: 56, height: 32))
    let shade = CALayer()
    shade.shadowOpacity = 1
    view.layer.addSublayer(shade)
    let row = UIView(frame: view.bounds.insetBy(dx: 8, dy: 8))
    view.addSubview(row)
    let button = Button(frame: row.bounds)
    button.tag = Int(id)
    let paint = CALayer()
    paint.frame = button.frame
    paint.backgroundColor = UIColor.red.withAlphaComponent(mode == "translucent" ? 0.5 : 1).cgColor
    paint.cornerRadius = 8
    row.layer.addSublayer(paint)
    row.addSubview(button)
    let ink = CALayer()
    ink.frame = button.bounds.insetBy(dx: 12, dy: 4)
    ink.backgroundColor = UIColor.white.cgColor
    button.layer.addSublayer(ink)
    session.addSubview(view)
    session.views[root] = view
    session.views[id] = button
    session.layers[id] = paint
    snap.nodes[root] = ExactSceneNode(node: root, generation: 1, width: 56, height: 32)
    snap.nodes[id] = ExactSceneNode(node: id, generation: 1, width: 40, height: 16)
    snap.parents[id] = Int64(root)
    snap.keyframeAnims[root] = ExactSceneKeyframeAnim(node: root, flags: 2)
    snap.keyframeWires[root] = Array(wire.utf8)
    snap.pressFeedback[id] = ExactScenePressFeedback(
      node: id, opacity: 1, scale: 0.95, bg_light: 0, bg_dark: 0, flags: MotionPressFlag.hasScale)
    session.syncMotionApply([root, id])
    triggerEvent(button, .touchDown)
    if mode != "quick" { MotionHost.attached(to: session)?.pressStates[id]?.downAt = 0 }
    if mode == "cancelThenTap" { triggerEvent(button, .touchCancel) }
    if mode != "held" {
      triggerEvent(button, mode == "cancel" ? .touchCancel : .touchUpInside)
    }
    if mode == "tapThenCancel" { triggerEvent(button, .touchCancel) }
    if mode == "covered" { view.addSubview(UIView(frame: row.frame)) }
    if mode == "offset" { paint.position.x += 2 }
    if mode == "moving" { row.layer.add(CABasicAnimation(keyPath: "position"), forKey: "move") }
    if mode == "rebound" { session.views[id] = UIControl(frame: button.frame) }
    snap.nodes[root] = nil
    snap.nodes[id] = nil
    session.prepareExitMotion(root)
    let ghost = session.layer.sublayers!.last!
    let image = ghost.contents as! CGImage
    func pixel(_ x: CGFloat, _ y: CGFloat) -> (UInt8, UInt8, UInt8, UInt8) {
      let scale = ghost.contentsScale
      let rect = CGRect(x: floor(x * scale), y: floor(y * scale), width: 1, height: 1)
      return centerPixelRGBA(image.cropping(to: rect)!)
    }
    check(view.captures == 1, "the exit must retain the displayed backdrop")
    let face = pixel(11, 16)
    let label = pixel(28, 16)
    if mode == "tap" {
      check(face.0 > 245 && face.1 < 5, "exit kept the shrunken button")
      check(label.0 > 245 && label.2 > 245, "exit lost the released button label")
      check(pixel(8, 8).0 < 5 && pixel(2, 16).1 > 110, "exit lost a corner or its backdrop")
    } else {
      check(
        face.0 < 5 && label.0 < 5 && label.1 > 110, "exit replaced displayed pixels for \(mode)")
    }
  }
}

@MainActor
func checkReturningExit(_ session: SessionView, _ snap: Snapshot, _ wires: [String]) {
  let parent = UIView(frame: session.bounds)
  session.addSubview(parent)
  let host = MotionHost.ensure(on: session)
  let initial = host.activeGhostCount
  var generation: UInt32 = 0
  var scoped = false
  func mount(_ id: UInt32, _ wire: String, as type: UIView.Type? = UILabel.self) -> CALayer {
    generation += 1
    snap.nodes[id] = ExactSceneNode(node: id, generation: generation, width: 100, height: 32)
    snap.keyframeAnims[id] = ExactSceneKeyframeAnim(node: id, flags: 2)
    snap.keyframeWires[id] = Array(wire.utf8)
    let frame = CGRect(x: 0, y: 0, width: 100, height: 32)
    let layer: CALayer
    if let type {
      let view = returningView(session, id, type) ?? type.init()
      view.frame = frame
      (view as? UILabel)?.text = "Tooltip"
      parent.addSubview(view)
      session.views[id] = view
      layer = view.layer
    } else {
      let returned = returningLayer(session, id)
      layer = scoped ? scopedPaint(returned) { nil } : returned ?? CALayer()
      suppressLayerActions(layer)
      layer.frame = frame
      parent.layer.addSublayer(layer)
      session.layers[id] = layer
    }
    session.syncMotionApply([id])
    return layer
  }
  func leave(_ id: UInt32) -> CALayer {
    snap.nodes[id] = nil
    session.prepareExitMotion(id)
    session.retireMotion(id)
    session.views.removeValue(forKey: id)?.removeFromSuperview()
    session.layers.removeValue(forKey: id)?.removeFromSuperlayer()
    check(host.activeGhostCount == initial + 1, "expected a single departing picture")
    return parent.layer.sublayers!.last!
  }
  func clear(_ id: UInt32) {
    session.retireMotion(id)
    session.views.removeValue(forKey: id)?.removeFromSuperview()
    session.layers.removeValue(forKey: id)?.removeFromSuperlayer()
    snap.nodes[id] = nil
    snap.keyframeAnims[id] = nil
    snap.keyframeWires[id] = nil
  }
  let sample = motionSampler()
  let sampleDelayed = motionSampler(delays: true)
  func checkPose(_ layer: CALayer, after time: Double, fraction: Double, opacity: Double) {
    let shown = sample(layer, time)
    let t = shown.transform
    check(abs(Double(shown.opacity) - opacity) < 0.01, "opacity \(shown.opacity) at \(time)")
    check(abs(t.m41 - 100 * fraction) < 0.01, "translation \(t.m41) at \(time)")
    check(abs(hypot(t.m11, t.m12) - (1 - fraction / 2)) < 0.01, "scale at \(time)")
    check(abs(atan2(t.m12, t.m11) * 180 / .pi - fraction * 30) < 0.1, "angle at \(time)")
  }

  _ = mount(701, wires[0])
  beginMotionResults(session)
  let departing = leave(701)
  let decoration = CALayer()
  departing.addSublayer(decoration)
  var cancelled: Bool?
  MotionResults.of(session).follow(701) { _, finished in
    cancelled = !finished
    return true
  }
  beginMotionResults(session)
  let other = mount(701, wires[1])
  check(
    departing.superlayer === parent.layer && other.animationKeys()?.isEmpty != false,
    "a different key with the same number took the exit")
  checkPose(departing, after: 0.8, fraction: 0.4, opacity: 0.6)
  session.exitTime += 0.8
  session.exitPresentation = { sample($0, session.exitTime) }
  let back = mount(702, wires[0])
  check(
    host.activeGhostCount == initial && parent.layer.sublayers?.count == 2,
    "the returning key still has two copies")
  session.exitPresentation = { _ in nil }
  check(back === departing, "the label lost its layer at the turn")
  check(back.sublayers == [decoration], "the mount should remove only the exit picture")
  check(other.animationKeys()?.isEmpty != false, "return moved the other key")
  checkPose(back, after: 0, fraction: 0.4, opacity: 0.6)
  session.syncMotionApply([702])
  checkPose(back, after: 0.4, fraction: 0.2, opacity: 0.8)
  let deadline = Date().addingTimeInterval(5)
  while cancelled == nil && Date() < deadline {
    RunLoop.main.run(mode: .default, before: deadline)
  }
  check(cancelled == true, "the interrupted exit must report cancellation")

  // Half of the 800 ms return was left. A new 200 ms exit takes 600 ms to undo.
  session.exitTime += 0.4
  session.exitPresentation = { sample($0, 0.4) }
  let again = leave(702)
  session.exitTime += 0.2
  session.exitPresentation = { _ in nil }
  checkPose(again, after: 0.2, fraction: 0.28, opacity: 0.72)
  let twice = mount(702, wires[0])
  checkPose(twice, after: 0.3, fraction: 0.14, opacity: 0.86)

  // Without a presentation layer, the session clock supplies the sample.
  // The new entrance owns opacity for 300 ms. The slide still takes 800 ms.
  _ = leave(701)
  session.exitTime += 0.8
  let entered = mount(701, wires[2])
  checkPose(entered, after: 0.15, fraction: 0.325, opacity: 0.8)
  clear(701)
  clear(702)
  let renderer = motionRenderer()
  renderer.layer = session.window!.layer
  // Detaching the renderer drops the live tracks at the next transaction flush.
  defer { renderer.layer = nil }
  parent.layer.speed = 0
  // A paint layer comes back the same with and without colour scopes.
  for (type, scopes): (UIView.Type?, Bool) in [
    (UILabel.self, false), (UIView.self, false), (nil, false), (nil, true),
  ] {
    scoped = scopes
    let source = mount(703, wires[0], as: type)
    withoutMotionActions {
      source.opacity = 0.75
      source.backgroundColor = UIColor.orange.cgColor
      source.cornerRadius = 8
      source.zPosition = 3
      source.anchorPoint = .zero
    }
    let box = leave(703)
    CATransaction.flush()
    check(box.presentation() != nil, "the exit must have been presented before reclaiming it")
    session.exitTime += 0.8
    let returned = mount(703, wires[0], as: type)
    check(
      box === returned && box.contents == nil, "the box must reuse its layer without the picture")
    let implicit = (returned.animationKeys() ?? []).filter { !$0.hasPrefix("exact.") }
    check(implicit.isEmpty, "implicit animations on the returned box \(implicit)")
    checkPose(returned, after: 0.4, fraction: 0.2, opacity: 0.725)
    clear(703)
  }
  scoped = false

  // The first entrance has a delay and only a final stop. The second declares 0% twice.
  for index in [3, 4] {
    _ = mount(704, wires[0])
    _ = leave(704)
    session.exitTime += 0.8
    let hint = mount(704, wires[index])
    if index == 3 {
      let held = sampleDelayed(hint, 0.05).opacity
      check(abs(held - 0.6) < 0.01, "delayed entrance jumped to \(held)")
    }
    let midway = sampleDelayed(hint, index == 3 ? 0.25 : 0.15).opacity
    check(abs(midway - 0.8) < 0.01, "entrance restarted at its authored opacity, got \(midway)")
    clear(704)
  }

  _ = mount(705, wires[5])
  let tint = leave(705)
  session.exitTime += 0.8
  // The presented frame predates the sample on the session clock.
  let shown = sample(tint, 0.6)
  session.exitPresentation = { _ in shown }
  let colored = mount(705, wires[5])
  session.exitPresentation = { _ in nil }
  let before = shown.backgroundColor!.components!
  let after = sample(colored, 0).backgroundColor!.components!
  check(
    zip(before, after).allSatisfy { abs($0 - $1) < 0.005 },
    "color jumped from \(before) to \(after)")
  clear(705)

  // A 2 s fade and 500 ms slide return separately. The next exit combines them.
  _ = mount(706, wires[6])
  _ = leave(706)
  session.exitTime += 0.8
  _ = mount(706, wires[0])
  session.exitTime += 0.2
  session.exitPresentation = { sample($0, 0.2) }
  _ = leave(706)
  session.exitPresentation = { _ in nil }
  session.exitTime += 0.2
  let combined = mount(706, wires[0])
  // After 200 ms back and 200 ms out, the slide still takes 500 ms and the fade 800 ms.
  let halfway = sample(combined, 0.4)
  check(abs(halfway.opacity - 0.815) < 0.01, "lost the longer fade, got \(halfway.opacity)")
  check(abs(halfway.transform.m41 - 12.8) < 0.01, "lost the shorter slide")
  clear(706)

  func turn(
    _ index: Int, after time: Double = 0.8, resting: CATransform3D = CATransform3DIdentity
  ) -> (Double) -> CALayer {
    mount(707, wires[index]).transform = resting
    _ = leave(707)
    session.exitTime += time
    let back = mount(707, wires[index])
    back.transform = resting
    return { sampleDelayed(back, $0) }
  }
  func expect(_ shown: CGFloat, _ value: CGFloat, _ what: String) {
    check(abs(shown - value) < 0.01, "\(what): expected \(value), got \(shown)")
  }
  // Of two entrances for one property the last wins. It takes 600 ms here, the first 300 ms.
  let pair = turn(7)
  expect(CGFloat(pair(0).opacity), 0.6, "two entrances jumped at the turn")
  expect(CGFloat(pair(0.3).opacity), 0.8, "two entrances halfway")
  clear(707)
  // The last waits 400 ms without a fill, so the first shows until then.
  let chain = turn(8)
  expect(CGFloat(chain(0).opacity), 0.6, "an entrance before a delayed one jumped")
  expect(CGFloat(chain(0.15).opacity), 0.8, "an entrance before a delayed one, halfway")
  expect(CGFloat(chain(0.55).opacity), 0.5, "the delayed entrance lost its own first frame")
  clear(707)
  // The exit fades. The entrance also moves, and has no fill during its delay of 100 ms.
  let hint = turn(9)
  expect(CGFloat(hint(0.05).opacity), 0.6, "opacity during the delay")
  expect(hint(0.05).transform.m41, 0, "a property of the entrance alone moved during the delay")
  expect(CGFloat(hint(0.25).opacity), 0.8, "opacity after the delay")
  expect(hint(0.25).transform.m41, 12, "translation after the delay")
  clear(707)
  // The scale reaches zero at 40% and stays there. The matrix on screen has no angle.
  session.exitPresentation = { sample($0, 1) }
  let flat = turn(10, after: 1)
  session.exitPresentation = { _ in nil }
  let grown = flat(0.5).transform
  expect(atan2(grown.m12, grown.m11) * 180 / .pi, 7.5, "angle after a scale of zero")
  clear(707)
  // A turn in space leaves half the width on screen, which is not a scale.
  snap.transforms[707] = ExactSceneTransform(
    node: 707, tx: 0, ty: 0, tx_pct: 0, ty_pct: 0, tz: 0, angle: 60, axis_y: 1, axis_z: 0)
  session.exitPresentation = { sample($0, 0.8) }
  let tilted = turn(11, resting: CATransform3DMakeRotation(.pi / 3, 0, 1, 0))
  session.exitPresentation = { _ in nil }
  expect(tilted(0).transform.m22, 0.8, "height of a tilted box")
  expect(tilted(0).transform.m11, 0.4, "width of a tilted box")
  clear(707)
  snap.transforms[707] = nil
  // The delay of 400 ms counts only for opacity, which has a first frame to hold.
  let held = turn(12, after: 1.2)
  expect(CGFloat(held(0.4).opacity), 0.3 + 0.7 / 3, "opacity over 1200 ms")
  expect(held(0.4).transform.m41, 20, "translation over 800 ms")
  clear(707)
  session.exitPresentation = { $0.presentation() }
  parent.removeFromSuperview()
}
