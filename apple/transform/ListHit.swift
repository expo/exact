import UIKit

@MainActor func boxPoint(_ child: UIView, _ point: CGPoint, _ view: UIView) -> CGPoint? {
  let layer = child.layer.presentation() ?? child.layer
  let m = layer.transform
  if CATransform3DIsAffine(m) && m.m11 * m.m22 == m.m12 * m.m21 { return nil }
  return layer.convert(point, from: layer.superlayer)
}
