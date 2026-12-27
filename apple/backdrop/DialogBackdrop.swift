import UIKit

private final class DialogBackdropView: UIVisualEffectView {
  var blur = false

  @objc func refreshMaterial() {
    let enabled = blur && !UIAccessibility.isReduceTransparencyEnabled
    if enabled != (effect != nil) {
      effect = enabled ? UIBlurEffect(style: .systemUltraThinMaterial) : nil
    }
  }
}

@MainActor func paintDialogBackdrop(
  _ panel: DialogHost.ContentController, _ row: ExactSceneDialog, _ host: SessionView
) {
  guard row.kind == 1, let snapshot = host.snapshot,
    let content = panel.viewIfLoaded as? SceneContent
  else { return }
  // A scene reorder can mount the card at index zero.
  let children = content.subviews
  let held = children.first { $0 is DialogBackdropView } as? DialogBackdropView
  let dim = UIColor.black.withAlphaComponent(0.2)
  guard row.backdrop_flags != 0 else {
    if let held {
      held.removeFromSuperview()
      content.overrideUserInterfaceStyle = .unspecified
      content.backgroundColor = dim
    }
    return
  }
  let view = held ?? DialogBackdropView(effect: nil)
  if held == nil {
    panel.modalTransitionStyle = .crossDissolve
    content.backgroundColor = .clear
    view.frame = content.bounds
    view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    view.isUserInteractionEnabled = false
    view.accessibilityElementsHidden = true
    NotificationCenter.default.addObserver(
      view, selector: #selector(DialogBackdropView.refreshMaterial),
      name: UIAccessibility.reduceTransparencyStatusDidChangeNotification, object: nil)
  }
  if children.first !== view { content.insertSubview(view, at: 0) }

  // The presented controller is outside the dialog's original view hierarchy.
  var style = UIUserInterfaceStyle.unspecified
  var node = Int64(row.node)
  while style == .unspecified, let id = UInt32(exactly: node) {
    style = host.views[id]?.overrideUserInterfaceStyle ?? .unspecified
    node = snapshot.parent(id)
  }
  if content.overrideUserInterfaceStyle != style { content.overrideUserInterfaceStyle = style }
  view.blur = row.backdrop_flags & 2 != 0
  view.refreshMaterial()
  view.contentView.backgroundColor =
    row.backdrop_flags & 1 == 0
    ? dim : host.dynamicColor(row.backdrop_light, row.backdrop_dark)
}
