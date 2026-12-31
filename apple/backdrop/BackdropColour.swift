import UIKit

private class DialogMaterial: UIVisualEffectView {
  var followsTint = false
  var colour: UIColor? {
    didSet { updateColour() }
  }

  // On iOS 26.5 with increased contrast, the effect view can keep the light
  // layer colour after its dynamic background has resolved to the dark one.
  private func updateColour() {
    if let colour {
      contentView.backgroundColor = colour.resolvedColor(with: traitCollection)
    }
  }

  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    if traitCollection.hasDifferentColorAppearance(comparedTo: previous) { updateColour() }
  }

  override func tintColorDidChange() {
    super.tintColorDidChange()
    if followsTint { contentView.backgroundColor = tintColor }
  }
}

@MainActor private func paintBackdropColour(
  _ view: DialogMaterial, _ snapshot: Snapshot, _ node: UInt32, _ host: SessionView
) -> Bool {
  let name = backdropName(snapshot, node)
  if name == "tintColor" {
    view.colour = nil
    // Assigning a literal to UIView.tintColor lets UIKit adjust it for contrast.
    let scoped = dialogTint(snapshot, node, host)
    view.followsTint = scoped == nil
    view.contentView.backgroundColor = scoped ?? view.tintColor
    return true
  }
  view.followsTint = false
  view.colour = backdropColour(name)
  return view.colour != nil
}
