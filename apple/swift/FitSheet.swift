import UIKit

// A sheet is larger than its page: behind the bar, in the bottom safe area, and
// for a moment below the page as it springs back to a stop. Continue a solid
// surface through the rest of the sheet without changing the measured height.
// `width` is the page's area, which leaves out the side safe areas in landscape.
@MainActor
func applyFitSheetGround(
  _ content: UIView, _ frame: CGRect, _ layer: CALayer?, traits: UITraitCollection? = nil,
  width: CGFloat? = nil, base: UIColor = .systemBackground
) {
  var ground = base
  if frame.minX == 0, frame.minY == 0, frame.width + 0.5 >= width ?? content.bounds.width,
    let layer, !layer.isHidden, layer.opacity == 1, layer.mask == nil, layer.cornerRadius == 0,
    let fill = opaqueGroundColor(of: layer, in: traits ?? content.traitCollection)
  {
    ground = fill
  } else if content.backgroundColor == .clear {
    // Preserve the sheet’s native material when the route
    // stops short of the trailing safe area.
    return
  }
  if content.backgroundColor != ground { content.backgroundColor = ground }
}
