func macListBase(_ r: ExactSceneTransform, _ size: CGSize) -> CATransform3D {
  let base = CATransform3DMakeTranslation(
    CGFloat(r.tx) + CGFloat(r.tx_pct) * size.width / 100,
    CGFloat(r.ty) + CGFloat(r.ty_pct) * size.height / 100, 0)
  let turn = CATransform3DRotate(base, r.planarAngle * .pi / 180, 0, 0, 1)
  return CATransform3DScale(turn, r.factors.x, r.factors.y, 1)
}

@MainActor func placeList(_ view: NSView, _ row: ExactSceneTransform?, _ size: CGSize) -> Bool {
  guard let layer = view.layer else { return false }
  guard let r = row, r.has_list != 0 else {
    clearMacList(layer)
    return false
  }
  let centre = CGPoint(x: size.width / 2, y: size.height / 2)
  let scaled = macListBase(r, size)
  let matrix = MotionList(r, centre: centre).applying(to: scaled, replacing: MotionList())
  holdMacList(layer, matrix)
  return true
}

@MainActor func clearMacList(_ layer: CALayer) {
  guard let previous = layer.value(forKey: "exactList") as? NSKeyValueObservation else { return }
  previous.invalidate()
  layer.setValue(nil, forKey: "exactList")
  if macListTransitions { layer.setValue(nil, forKey: "exactFunctions") }
  layer.transform = CATransform3DIdentity
}

@MainActor func holdMacList(_ layer: CALayer, _ matrix: CATransform3D) {
  let previous = layer.value(forKey: "exactList") as? NSKeyValueObservation
  if previous != nil, CATransform3DEqualToTransform(layer.transform, matrix) { return }
  previous?.invalidate()
  layer.transform = matrix
  // AppKit resets the backing layer on attachment and frame changes, even
  // when the box needs no repaint. Only a listed box owns this observation.
  let observation = layer.observe(\.transform) { layer, _ in
    if CATransform3DIsIdentity(layer.transform), !CATransform3DIsIdentity(matrix) {
      layer.transform = matrix
    }
  }
  layer.setValue(observation, forKey: "exactList")
}

@MainActor func listHit(_ view: NSView, _ local: CGPoint) -> CGPoint? {
  guard let layer = view.layer, layer.value(forKey: "exactList") != nil else { return local }
  let m = (layer.presentation() ?? layer).affineTransform()
  guard m.a * m.d != m.b * m.c else { return nil }
  return local.applying(m.inverted())
}

@MainActor func listWindowPoint(_ view: NSView, _ point: CGPoint) -> CGPoint? {
  let parent = view.superview
  guard let p = parent.map({ listWindowPoint($0, point) }) ?? point else { return nil }
  return listHit(view, view.convert(p, from: parent))
}
