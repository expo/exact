import QuartzCore

// A role occupies the low byte and leaves both packed colours empty.
private func hoverFlags(_ row: ExactSceneHoverFeedback) -> UInt32 {
  row.flags & (row.roles & 0xff == 0 ? 7 : 3)
}

func hasHoverLook(_ scene: Snapshot, _ id: UInt32) -> Bool {
  guard let row = hoverLook(scene, id) else { return false }
  return row.up == 0 && hoverFlags(row) != 0
}

@MainActor func clearHoverPaint(_ layer: CALayer) {
  layer.removeAnimation(forKey: "exact.hover.backgroundColor")
  layer.removeAnimation(forKey: "exact.hover.fillColor")
  layer.removeAnimation(forKey: "exact.hover.opacity")
  layer.removeAnimation(forKey: "exact.hover.transform")
}

// Keep the model layer at rest so a revision under the pointer survives a leave.
@MainActor func paintHover(
  _ layer: CALayer, fill: CALayer, row: ExactSceneHoverFeedback?, colour: CGColor?,
  rest: ExactSceneTransform?, siblings: [CALayer], pressed: UInt32
) {
  // PressFeedback uses bits 0, 2 and 3 for opacity, scale and background.
  let overridden = (pressed & 1) | ((pressed & 12) >> 1)
  let flags = (row.map(hoverFlags) ?? 0) & ~overridden
  func show(_ target: CALayer, _ path: String, _ value: Any?) {
    let key = "exact.hover." + path
    guard let value else {
      target.removeAnimation(forKey: key)
      return
    }
    let animation = CABasicAnimation(keyPath: path)
    animation.fromValue = value
    animation.toValue = value
    animation.beginTime = target.convertTime(CACurrentMediaTime(), from: nil)
    animation.duration = 0.001
    animation.fillMode = .both
    animation.isRemovedOnCompletion = false
    target.add(animation, forKey: key)
  }
  show(fill, fill is CAShapeLayer ? "fillColor" : "backgroundColor", flags & 4 != 0 ? colour : nil)
  // The outer shadow is a sibling. Its own centre can differ from the rotated box’s.
  let sx = CGFloat(rest?.scale ?? 1)
  let sy = CGFloat(rest?.scale_y ?? 1)
  for part in [layer] + siblings {
    show(part, "opacity", flags & 1 != 0 ? row?.opacity : nil)
    var transform: NSValue?
    if let row, flags & 2 != 0, sx != 0, sy != 0 {
      let centre = CGPoint(x: layer.bounds.midX, y: layer.bounds.midY)
      let point = part.convert(centre, from: layer)
      let x = point.x - part.bounds.minX - part.bounds.width * part.anchorPoint.x
      let y = point.y - part.bounds.minY - part.bounds.height * part.anchorPoint.y
      var value = CATransform3DTranslate(part.transform, x, y, 0)
      value = CATransform3DScale(value, CGFloat(row.scale_x) / sx, CGFloat(row.scale_y) / sy, 1)
      transform = NSValue(caTransform3D: CATransform3DTranslate(value, -x, -y, 0))
    }
    show(part, "transform", transform)
  }
}
