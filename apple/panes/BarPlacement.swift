import UIKit

let barPlacementMask: UInt32 = 3 << 23

@MainActor func overflowCommands(_ buttons: [UIBarButtonItem]) -> [UIMenuElement] {
  buttons.compactMap { button in
    guard let action = button.primaryAction else { return button.menu }
    return UIAction(
      title: button.title ?? button.accessibilityLabel ?? "", image: button.image,
      attributes: button.isEnabled ? [] : [.disabled]
    ) { [weak button] _ in
      guard let button, button.isEnabled else { return }
      action.performWithSender(button, target: nil)
    }
  }
}

@MainActor func installBarPlacements(
  _ bar: UINavigationItem, _ pinned: [UIBarButtonItem], _ overflow: [UIBarButtonItem]
) {
  if !pinned.isEmpty || bar.pinnedTrailingGroup?.barButtonItems.first is ProjectedBarButton {
    bar.pinnedTrailingGroup =
      pinned.isEmpty
      ? nil : UIBarButtonItemGroup(barButtonItems: pinned, representativeItem: nil)
  }
  bar.additionalOverflowItems =
    overflow.isEmpty
    ? nil
    : UIDeferredMenuElement.uncached { complete in
      complete(overflowCommands(overflow))
    }
}
