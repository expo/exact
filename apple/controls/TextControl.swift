import UIKit

// Inline controls leave their words to the paragraph. A standalone control owns its label.
final class TextControl: SceneControlBase {
  let label = PlatformLabel()

  override func layoutSubviews() {
    super.layoutSubviews()
    if label.superview == nil { addSubview(label) }
    label.frame = bounds
  }

  func apply(_ host: SessionView, _ id: UInt32) {
    let ink: ExactSceneTextColour? = host.snapshot?.row(id, .textcolour)
    var colour = UIColor.label
    #if APPEARANCE
      colour = host.labelInk(ink)
    #endif
    #if HREFS
      if ink == nil && host.snapshot?.row(id, .href) as ExactSceneHref? != nil { colour = .link }
    #endif
    if label.textColor != colour { label.textColor = colour }
    label.numberOfLines = 0
    label.isAccessibilityElement = false
    host.applyLabel(label, id)
  }
}
