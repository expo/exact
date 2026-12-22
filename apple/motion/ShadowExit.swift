import UIKit

@MainActor
func drawExitShadows(
  _ view: UIView, over paint: CALayer?, from presented: CALayer?, bounds: CGRect,
  in context: CGContext
) -> Bool {
  func hasShadow(_ layer: CALayer) -> Bool {
    layer.shadowOpacity > 0 || layer.sublayers?.contains(where: hasShadow) == true
  }
  guard presented?.bounds == bounds, hasShadow(view.layer) else { return false }
  // CALayer.render omits shadows. Capture the displayed subtree over the separate paint.
  paint?.render(in: context)
  let rect = CGRect(origin: .zero, size: bounds.size)
  if view.drawHierarchy(in: rect, afterScreenUpdates: false) { return true }
  // Discard partial pixels before the caller redraws both layers.
  context.clear(rect)
  return false
}

// A new outer shadow joins the running tracks. Only the owner signals completion.
@MainActor func inheritShadowKeyframes(_ owner: CALayer, _ shadow: CALayer) {
  for key in owner.animationKeys() ?? []
  where key.hasPrefix("exact.keyframe.") && MotionHost.KeyframeLayers.movesShadow(key) {
    guard let track = owner.animation(forKey: key)?.copy() as? CAKeyframeAnimation else { continue }
    track.delegate = nil
    shadow.add(track, forKey: key)
  }
}
