import UIKit

private final class BottomAction: UIButton {
  weak var item: UIBarButtonItem?

  override var accessibilityIdentifier: String? {
    get { item?.accessibilityIdentifier }
    set {}
  }
}

@MainActor func isBottomAction(_ item: UIBarButtonItem) -> Bool {
  item.customView is BottomAction
}

@MainActor func showBottomAction(_ item: UIBarButtonItem, title: String) {
  guard !title.isEmpty, let image = item.image, let action = item.primaryAction,
    item.menu == nil
  else { return }

  action.title = item.title ?? title
  action.image = image
  if !item.isEnabled { action.attributes.insert(.disabled) }
  item.menuRepresentation = action

  var face = UIButton.Configuration.plain()
  face.image = image
  face.imagePadding = 6
  face.title = title
  face.titleLineBreakMode = .byTruncatingTail
  let button = BottomAction(configuration: face)
  button.item = item
  button.addAction(action, for: .primaryActionTriggered)
  button.isEnabled = item.isEnabled
  button.isAccessibilityElement = true
  button.accessibilityLabel = item.accessibilityLabel
  button.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
  item.customView = button
}
