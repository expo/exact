func hasHoverLook(_ scene: Snapshot, _ id: UInt32) -> Bool {
  guard let row = hoverLook(scene, id) else { return false }
  return row.up == 0 && row.flags & 7 != 0
}

@MainActor func drawHover(_ host: SessionView, _ id: UInt32, _ inside: Bool) {
  let down = (host.views[id] as? SceneControlView)?.pressed == true
  let press: ExactScenePressFeedback? = down ? host.snapshot?.row(id, .pressfeedback) : nil
  drawHover(host, id, inside, press?.flags ?? 0)
}

@MainActor func hoverPress(_ host: SessionView, _ id: UInt32, _ flags: UInt32) {
  if host.hoverPath.contains(where: { $0.node == id }) {
    drawHover(host, id, true, flags)
  }
}

@MainActor private func drawHover(
  _ host: SessionView, _ id: UInt32, _ inside: Bool, _ pressed: UInt32
) {
  guard let view = host.views[id], let layer = view.layer else { return }
  let row: ExactSceneHoverFeedback? = host.snapshot.flatMap { scene in
    guard inside, let node = scene.node(id), node.flags & SceneFlag.disabled == 0,
      !scene.inert(id), let row = hoverLook(scene, id), row.up == 0
    else { return nil }
    return row
  }
  let colour = row.map { packedCGColor(macViewIsDark(view) ? $0.bg_dark : $0.bg_light) }
  let fill = (view as? SceneBoxView)?.fillLayer ?? layer
  if fill !== layer { layer.removeAnimation(forKey: "exact.hover.backgroundColor") }
  paintHover(
    layer, fill: fill, row: row, colour: colour,
    pressed: pressed)
}

@MainActor func refreshHoverLook(_ host: SessionView) {
  guard let scene = host.snapshot else { return }
  for target in host.hoverPath {
    let id = target.node
    drawHover(host, id, scene.node(id)?.generation == target.generation)
  }
}
