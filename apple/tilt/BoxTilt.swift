import QuartzCore

/// A press inverts the projection of the box plane (z = 0). At an offset pivot
/// perspective can leave a nonzero x scale even when the box is edge-on.
func collapsedProjection(_ m: CATransform3D) -> Bool {
  let xy = m.m11 * m.m22 - m.m12 * m.m21
  let yw = m.m21 * m.m42 - m.m22 * m.m41
  let wx = m.m41 * m.m12 - m.m42 * m.m11
  let determinant = m.m44 * xy + m.m14 * yw + m.m24 * wx
  return !determinant.isFinite || abs(determinant) < 1e-12
}
