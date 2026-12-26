import UIKit

/// The numbers of a `HoverEvent`: the box of an element, or the part of an inline element under
/// the pointer, from the viewport, and 1 for a pencil. Only a pencil hovers at a distance.
@MainActor func hoverBox(
  _ host: SessionView, _ view: UIView, _ sample: UIHoverGestureRecognizer, _ part: CGRect?
) -> String {
  // A modal has a window of its own.
  let box = view.convert(part ?? view.bounds, to: host.window === view.window ? host : nil)
  return "\(box.minX),\(box.minY),\(box.width),\(box.height),\(sample.zOffset > 0 ? 1 : 0)"
}
