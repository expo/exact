import UIKit

@MainActor func refreshEnteredHover(_ host: SessionView, _ id: UInt32) {
  guard let view = host.views[id],
    let sample = view.gestureRecognizers?.first(where: { $0 is SceneHover }) as? SceneHover,
    sample.entered
  else { return }
  drawHover(host, view, true)
}

@MainActor func retireHoverPaint(_: SessionView, _ layer: CALayer) {
  clearHoverPaint(layer)
}

@MainActor func drawHover(_ host: SessionView, _ view: UIView, _ inside: Bool) {
  guard let id = UInt32(exactly: view.tag) else { return }
  let row: ExactSceneHoverFeedback? = host.snapshot.flatMap { scene in
    guard inside, let node = scene.node(id), node.flags & SceneFlag.disabled == 0,
      !scene.inert(id), let look = hoverLook(scene, id), look.up == 0
    else { return nil }
    return look
  }
  #if UNIFORM
    UniformPages.of(host)?.state(.over, id, row != nil, scales: (row?.flags ?? 0) & 2 != 0)
    let ground: ExactSceneHoverFeedback? = nil
  #else
    let ground = row
  #endif
  let colour = ground.map {
    if #available(iOS 17, *) { view.updateTraitsIfNeeded() }
    return host.packedColour($0.bg_light, $0.bg_dark, in: view.traitCollection).cgColor
  }
  let sample = view.gestureRecognizers?.first { $0 is SceneHover } as? SceneHover
  let face = boxEdgeFace(view).layer
  let fill = host.layers[id] ?? face
  if face !== view.layer { view.layer.removeAnimation(forKey: "exact.hover.backgroundColor") }
  if fill !== face { face.removeAnimation(forKey: "exact.hover.backgroundColor") }
  let nested = fill !== face && host.independentPaint(id) == nil
  if nested {
    fill.removeAnimation(forKey: "exact.hover.opacity")
    fill.removeAnimation(forKey: "exact.hover.transform")
  }
  var siblings = outerShadowLayers(host, id)
  if fill !== face && !nested { siblings.append(fill) }
  paintHover(
    view.layer, fill: fill, row: row, colour: colour,
    rest: host.snapshot?.row(id, .transform), siblings: siblings,
    pressed: sample?.pressed ?? 0)
}

@MainActor func hoverPress(_ host: SessionView, _ view: UIView, _ flags: UInt32) {
  guard let sample = view.gestureRecognizers?.first(where: { $0 is SceneHover }) as? SceneHover
  else { return }
  sample.pressed = flags
  if sample.entered { drawHover(host, view, true) }
}

private func outerShadowLayers<T: UIView>(_: T, _: UInt32) -> [CALayer] { [] }
private func boxEdgeFace(_ view: some UIView) -> UIView { view }
