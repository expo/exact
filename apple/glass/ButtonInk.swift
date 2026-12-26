import UIKit

/// `prominentGlass()` filters a title of one colour for contrast with the appearance, not with the
/// button's tint: a dark ink turns white in the dark appearance, also on a light button. UIKit
/// leaves a text that has a background colour unfiltered.
@MainActor func buttonInkKeeper(_ view: SessionView, _ style: UInt32) -> ButtonInkKeep? {
  guard style == ButtonFaceOverride.prominentGlass, #available(iOS 26.0, *) else { return nil }
  func unfiltered(
    _ prior: UIConfigurationTextAttributesTransformer?
  ) -> UIConfigurationTextAttributesTransformer {
    .init { incoming in
      var out = prior?(incoming) ?? incoming
      out.uiKit.backgroundColor = .clear
      return out
    }
  }
  return { config in
    config.titleTextAttributesTransformer = unfiltered(config.titleTextAttributesTransformer)
    config.subtitleTextAttributesTransformer = unfiltered(config.subtitleTextAttributesTransformer)
  }
}
