import UIKit

/// The colour that the page of a route sheet continues under its bar, where the bar
/// must follow it: an opaque bar takes it, and a title that is hard to read on it changes.
@MainActor func barGround(
  _ host: SessionView, _ page: UIViewController, _ node: UInt32, _ bar: UINavigationBar,
  opaque: Bool
) -> BarGround? {
  guard sheetEntry(host, node) != nil, let ground = page.viewIfLoaded?.backgroundColor,
    ground.cgColor.alpha == 1,
    ground != .systemBackground, ground != .systemGroupedBackground
  else { return nil }
  let ink = barInk(ground, bar.traitCollection)
  return opaque || ink != nil ? BarGround(color: ground, ink: ink) : nil
}

/// The other scheme's label colour, when the bar's own has a contrast under 3:1.
private func barInk(_ ground: UIColor, _ traits: UITraitCollection) -> UIColor? {
  func luminance(_ color: UIColor) -> CGFloat {
    var (r, g, b): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
    color.resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: nil)
    let linear = [r, g, b].map { value in
      let c = min(max(value, 0), 1)
      return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
    }
    return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
  }
  let (under, label) = (luminance(ground), luminance(.label))
  guard (max(under, label) + 0.05) / (min(under, label) + 0.05) < 3 else { return nil }
  return .label.resolvedColor(
    with: UITraitCollection(userInterfaceStyle: label > 0.5 ? .light : .dark))
}
