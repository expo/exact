import UIKit

let barPlacementMask: UInt32 = 3 << 23

// Attach ownership to the provider so a module can replace it independently.
private var overflowKey: UnsafeRawPointer {
  unsafeBitCast(ProjectedBarButton.self, to: UnsafeRawPointer.self)
}

@MainActor func projectedOverflow(_ bar: UINavigationItem) -> [UIBarButtonItem] {
  guard let provider = bar.additionalOverflowItems else { return [] }
  return objc_getAssociatedObject(provider, overflowKey) as? [UIBarButtonItem] ?? []
}

// More has no public bar button item to anchor a presentation.
@MainActor func barPopoverSource(_ item: UIBarButtonItem)
  -> UIPopoverPresentationControllerSourceItem
{
  if let owner = (item as? ProjectedBarButton)?.owner,
    projectedOverflow(owner.navigationItem).contains(item), let nav = owner.navigationController
  {
    return nav.navigationBar
  }
  return item
}

@MainActor func overflowCommands(_ buttons: [UIBarButtonItem]) -> [UIMenuElement] {
  buttons.compactMap { button in
    let title = button.title ?? button.accessibilityLabel ?? ""
    let action = UIAction(
      title: title, image: button.image, attributes: button.isEnabled ? [] : [.disabled]
    ) { [weak button] _ in
      guard let button, button.isEnabled else { return }
      button.primaryAction?.performWithSender(button, target: nil)
    }
    guard button.isEnabled, let menu = button.menu else { return action }
    let children = button.primaryAction == nil ? menu.children : [action] + menu.children
    return UIMenu(title: title, image: button.image, children: children)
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
  if overflow.isEmpty {
    if !projectedOverflow(bar).isEmpty { bar.additionalOverflowItems = nil }
    return
  }
  let provider = UIDeferredMenuElement.uncached { complete in
    complete(overflowCommands(overflow))
  }
  objc_setAssociatedObject(provider, overflowKey, overflow, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  bar.additionalOverflowItems = provider
}
