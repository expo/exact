import QuartzCore

// Keep the model layer at rest so a revision under the pointer survives a leave.
@MainActor func paintHover(
  _ layer: CALayer, fill: CALayer, row: ExactSceneHoverFeedback?, colour: CGColor?,
  rest: ExactSceneTransform?, siblings: [CALayer], pressed: UInt32
) {
  // PressFeedback uses bits 0, 2 and 3 for opacity, scale and background.
  let overridden = (pressed & 1) | ((pressed & 12) >> 1)
  let flags = (row?.flags ?? 0) & ~overridden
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
  // Each layer already carries the resting scale in its transform.
  let sx = CGFloat(rest?.scale ?? 1)
  let sy = CGFloat(rest?.scale_y ?? 1)
  for part in [layer] + siblings {
    show(part, "opacity", flags & 1 != 0 ? row?.opacity : nil)
    var transform: NSValue?
    if let row, flags & 2 != 0, sx != 0, sy != 0 {
      let x = part.bounds.width * (0.5 - part.anchorPoint.x)
      let y = part.bounds.height * (0.5 - part.anchorPoint.y)
      var value = CATransform3DTranslate(part.transform, x, y, 0)
      value = CATransform3DScale(value, CGFloat(row.scale_x) / sx, CGFloat(row.scale_y) / sy, 1)
      transform = NSValue(caTransform3D: CATransform3DTranslate(value, -x, -y, 0))
    }
    show(part, "transform", transform)
  }
}
