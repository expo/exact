func macMouseGesture(_ scene: Snapshot, _ id: UInt32) -> Bool {
  var spec = scene.sideText(id, .gesture)
  return spec.withUTF8 { exact_mac_mouse_gesture($0.baseAddress, $0.count) }
}

func macPinches(_ scene: Snapshot, _ id: UInt32) -> Bool {
  guard exact_snapshot_row(scene.raw, SceneTable.gesture.rawValue, UInt64(id)) != nil else {
    return false
  }
  return pinchThreshold(scene.sideText(id, .gesture)) >= 0
}

private func pinchThreshold(_ text: String) -> Double {
  var spec = text
  return spec.withUTF8 { exact_mac_pinch_threshold($0.baseAddress, $0.count) }
}

@MainActor final class MacPinch {
  private struct Contact {
    let target: (UInt32, UInt32)
    let spec: String
    let minimum: Double
    var scale = 1.0
    var point = NSPoint.zero
    var active = false
    var pending = false

    func value(_ cancelled: Bool) -> String {
      "\(cancelled ? 1 : scale),\(point.x),\(point.y)"
    }
  }

  private var contact: Contact?
  var timerPending = false

  private func begin(_ host: SessionView, _ at: NSPoint) -> Contact? {
    guard let scene = host.snapshot else { return nil }
    var hit = host.contentHit(at: at)
    while let view = hit, view !== host.pointerRoot {
      hit = view.superview
      let box = view as? SceneBoxView
      guard box?.pointerEventsNone != true, let id = box?.nodeId ?? pinchScroll(view),
        macMounts(host, id, view), let node = scene.node(id),
        node.flags & SceneFlag.disabled == 0, !scene.inert(id),
        exact_snapshot_row(scene.raw, SceneTable.gesture.rawValue, UInt64(id)) != nil
      else { continue }
      let spec = scene.sideText(id, .gesture)
      let delta = pinchThreshold(spec)
      if delta >= 0 { return Contact(target: (id, node.generation), spec: spec, minimum: delta) }
    }
    return nil
  }

  func route(_ input: MacPointerInput, _ host: SessionView, _ event: NSEvent, _ window: NSWindow?)
    -> Bool
  {
    guard window != nil else { return false }
    return magnify(input, host, event.phase, event.magnification, event.locationInWindow)
  }

  func magnify(
    _ input: MacPointerInput, _ host: SessionView, _ phase: NSEvent.Phase, _ delta: CGFloat,
    _ at: NSPoint
  ) -> Bool {
    if phase == .began {
      cancel(input)
      contact = begin(host, at)
      if contact != nil { input.sessionView = host }
    }
    guard var c = contact else { return false }
    if phase == .cancelled {
      cancel(input)
      return true
    }
    let lastChange = phase == .ended && c.pending ? c.value(false) : nil
    c.point = host.pointerRoot.convert(at, from: nil)
    c.scale *= 1 + Double(delta)
    guard c.scale.isFinite && c.scale > 0 else {
      cancel(input)
      return true
    }
    c.active = c.active || abs(c.scale - 1) >= c.minimum
    if phase == .ended {
      contact = nil
      if let lastChange { input.send(host, c.target, .pinch, lastChange) }
      if c.active { input.send(host, c.target, .pinchrelease, c.value(false)) }
    } else {
      let schedule = c.active && !c.pending
      c.pending = c.active
      contact = c
      if schedule { input.schedule(host) }
    }
    return true
  }

  func flush(_ input: MacPointerInput) {
    guard let c = contact, c.pending, let host = input.sessionView else { return }
    contact?.pending = false
    input.send(host, c.target, .pinch, c.value(false))
  }

  func revalidate(_ input: MacPointerInput, _ host: SessionView) {
    guard let c = contact else { return }
    guard let scene = host.snapshot, scene.node(c.target.0)?.generation == c.target.1 else {
      contact = nil
      return
    }
    if scene.sideText(c.target.0, .gesture) != c.spec { cancel(input) }
  }

  func cancel(_ input: MacPointerInput) {
    let held = contact
    contact = nil
    if let c = held, c.active, let host = input.sessionView, !host.retired {
      input.send(host, c.target, .pinchrelease, c.value(true))
    }
  }
}
