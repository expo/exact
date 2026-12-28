import UIKit

// A separate type distinguishes the owner's clip from overflow masks on containers.
private final class LeafMask: CAShapeLayer {}

@MainActor func leafClipContains(_ view: UIView, _ point: CGPoint) -> Bool {
  guard let mask = view.layer.mask as? LeafMask else { return true }
  return mask.path?.contains(point) == true
}

@MainActor func buttonClipContains(_ button: UIButton, _ point: CGPoint) -> Bool {
  leafClipContains(button, point)
}

@MainActor func clearButtonClip(_ button: UIButton) {
  if button.layer.mask is LeafMask { button.layer.mask = nil }
}

extension ExactInsetClip {
  func rect(_ bounds: CGRect) -> CGRect {
    func edge(_ value: Float, _ bit: UInt32, _ extent: CGFloat) -> CGFloat {
      percent & bit == 0 ? CGFloat(value) : CGFloat(value) / 100 * extent
    }
    let x = edge(left, 8, bounds.width)
    let y = edge(top, 1, bounds.height)
    let w = bounds.width - x - edge(right, 2, bounds.width)
    let h = bounds.height - y - edge(bottom, 4, bounds.height)
    return CGRect(x: bounds.minX + x, y: bounds.minY + y, width: max(0, w), height: max(0, h))
  }
}

@MainActor func maskLeaf(_ layer: CALayer, _ clip: ExactInsetClip?) {
  guard let clip else {
    if layer.mask is LeafMask { layer.mask = nil }
    return
  }
  let mask = (layer.mask as? LeafMask) ?? LeafMask()
  suppressLayerActions(mask)
  mask.frame = layer.bounds
  let rect = clip.rect(mask.bounds)
  mask.path = rect.isEmpty ? CGMutablePath() : CGPath(rect: rect, transform: nil)
  if layer.mask !== mask { layer.mask = mask }
}

@MainActor func applyLeafClip(_ host: SessionView, _ id: UInt32) {
  guard let snapshot = host.snapshot, let view = host.views[id] else { return }
  let clip = exact_snapshot_inset_clip(snapshot.raw, id)?.pointee
  maskLeaf(view.layer, clip)
  if let layer = host.layers[id] { maskLeaf(layer, clip) }
}

@MainActor func mountLeafClip(_ host: SessionView, _ id: UInt32) {
  applyLeafClip(host, id)
}

@MainActor func hasLeafClip(_ view: UIView) -> Bool {
  view.layer.mask is LeafMask
}

// Default accessibility activation can synthesize a tap outside the visible rectangle.
@MainActor func activateClippedButton(_ control: UIControl) -> Bool {
  guard control.isEnabled && control.isUserInteractionEnabled else { return false }
  control.sendActions(for: .touchUpInside)
  return true
}

extension SceneControl {
  override func accessibilityActivate() -> Bool {
    guard hasLeafClip(self) else { return super.accessibilityActivate() }
    return activateClippedButton(self)
  }
}
