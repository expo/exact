@MainActor func drawHover(_ host: SessionView, _ id: UInt32, _ inside: Bool) {
  let control = host.views[id] as? SceneControlView
  let press = host.snapshot.flatMap { snapshot in
    control.flatMap { heldPress($0, $0.pressed, snapshot) }
  }
  drawHover(host, id, inside, press?.flags ?? 0)
}

@MainActor func hoverPress(_ host: SessionView, _ id: UInt32, _ flags: UInt32) {
  let over = macLookPath(host).contains { $0.node == id }
  if over || macKeyLookID(host) == id {
    drawHover(host, id, over, flags)
  }
}

@MainActor private func drawHover(
  _ host: SessionView, _ id: UInt32, _ inside: Bool, _ pressed: UInt32
) {
  guard let view = host.views[id], let layer = view.layer else { return }
  var row: ExactSceneHoverFeedback? = host.snapshot.flatMap { scene in
    guard inside, let node = scene.node(id), node.flags & SceneFlag.disabled == 0,
      !scene.inert(id), let row = hoverLook(scene, id), row.up == 0
    else { return nil }
    return row
  }
  turnMacUniform(host, over: id, row != nil, (row?.flags ?? 0) & 2 != 0)
  applyFocusLook(host, view, &row)
  let ground = macosIsUniform ? nil : row
  let colour = ground.map { packedCGColor(macViewIsDark(view) ? $0.bg_dark : $0.bg_light) }
  let box = view as? SceneBoxView
  let fill = box?.fillLayer ?? box?.paintSurface.layer ?? layer
  paintHover(
    layer, fill: fill, row: row, colour: colour,
    rest: host.snapshot?.row(id, .transform),
    siblings: appOuterShadowCarriers(host, id).compactMap { $0.layer }, pressed: pressed)
}

@MainActor func refreshHoverLook(_ host: SessionView) {
  guard let scene = host.snapshot else { return }
  let path = macLookPath(host)
  if let id = macKeyLookID(host), !path.contains(where: { $0.node == id }) {
    drawHover(host, id, false)
  }
  for target in path {
    let id = target.node
    drawHover(host, id, scene.node(id)?.generation == target.generation)
  }
}

func hasHoverLook(_ scene: Snapshot, _ node: ExactSceneNode) -> Bool {
  hasHoverLook(scene, node.node)
}

@MainActor func resetHoverPaint(_ box: SceneBoxView) {
  if let fill = box.fillLayer ?? box.paintSurface.layer, fill !== box.layer {
    clearHoverPaint(fill)
  }
  guard let layer = box.layer else { return }
  if layer.animation(forKey: "exact.hover.transform") != nil
    || layer.animation(forKey: "exact.hover.opacity") != nil,
    let host = box.enclosingSessionView()
  {
    for shadow in appOuterShadowCarriers(host, box.nodeId) {
      if let carrier = shadow.layer { clearHoverPaint(carrier) }
    }
  }
  clearHoverPaint(layer)
}

// AppKit can install a rounded fill after the revision has refreshed the hover look.
@MainActor func moveHoverFill(_ box: SceneBoxView, _ old: CALayer?, _ new: CALayer?) {
  guard let source = old ?? box.paintSurface.layer, let target = new ?? box.paintSurface.layer
  else { return }
  let path = source is CAShapeLayer ? "fillColor" : "backgroundColor"
  guard let animation = source.animation(forKey: "exact.hover." + path)?.copy() as? CABasicAnimation
  else { return }
  source.removeAnimation(forKey: "exact.hover." + path)
  let next = target is CAShapeLayer ? "fillColor" : "backgroundColor"
  animation.keyPath = next
  target.add(animation, forKey: "exact.hover." + next)
}

@MainActor private func heldPress<T>(_: T, _: Bool, _: Snapshot) -> ExactScenePressFeedback? { nil }

@MainActor private func macKeyLookID<T>(_: T) -> UInt32? { nil }
@MainActor private func applyFocusLook<T>(_: T, _: NSView, _: inout ExactSceneHoverFeedback?) {}
