import UIKit

/// What the bar takes from a page that continues its colour under it: an opaque bar of a sheet
/// takes the colour, and a title that is hard to read on it changes.
@MainActor func barGround(
  _ host: SessionView, _ page: UIViewController, _ node: UInt32, _ bar: UINavigationBar,
  opaque: Bool
) -> BarGround? {
  guard let entry = groundEntry(host, node), let ground = page.viewIfLoaded?.backgroundColor,
    ground.cgColor.alpha == 1,
    ground != .systemBackground, ground != .systemGroupedBackground,
    ground != groupedPageColour(host)
  else { return nil }
  let ink = barInk(ground, barTraits(host, node, bar))
  let fills =
    opaque && entry.modal_group != 0 && entry.presentation != ScenePresentation.fullscreen.rawValue
  return fills || ink != nil ? BarGround(color: fills ? ground : nil, ink: ink) : nil
}

@MainActor private func barTraits(_: some UIView, _: UInt32, _ bar: UINavigationBar)
  -> UITraitCollection
{ bar.traitCollection }

private func groupedPageColour(_: some UIView) -> UIColor? { nil }
