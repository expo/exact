import QuartzCore

struct BoxTilt: Equatable {
  let degrees: Float
  let distance: Float

  func applying(to base: CATransform3D) -> CATransform3D {
    guard degrees != 0 else { return base }
    var projection = CATransform3DIdentity
    if distance > 0 { projection.m34 = -1 / CGFloat(distance) }
    let turn = CATransform3DRotate(projection, CGFloat(degrees) * .pi / 180, 0, 1, 0)
    return CATransform3DConcat(turn, base)
  }
}

func listProjection(_ row: ExactSceneTransform?) -> BoxTilt {
  BoxTilt(degrees: row?.turn_y ?? 0, distance: row?.perspective ?? 0)
}
