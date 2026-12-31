import UIKit

@MainActor func centerContains(_ bar: UINavigationItem, _ item: UIBarButtonItem) -> Bool {
  bar.centerItemGroups.contains { $0.barButtonItems.contains(item) }
}

@MainActor func installBarCustomization(
  _ bar: UINavigationItem, _ buttons: (UInt32) -> [(UIBarButtonItem, String)]
) -> UInt32 {
  guard UIDevice.current.userInterfaceIdiom == .pad else { return 0 }
  let flag: UInt32 = 1 << 29
  let items = buttons(flag)
  guard !items.isEmpty else {
    if bar.centerItemGroups.contains(where: { $0.barButtonItems.first is ProjectedBarButton }) {
      bar.centerItemGroups = []
      bar.customizationIdentifier = nil
      bar.style = .navigator
    }
    return 0
  }

  // UIKit owns the order and visibility. The current projection owns the actions.
  var groups: [UIBarButtonItemGroup] = []
  for (item, spec) in items {
    if let group = item.buttonGroup {
      groups.append(group)
      continue
    }
    var fields = ChromeItemFields(spec)
    _ = fields.button()
    let scope = fields.read()
    let key = fields.read()
    if bar.customizationIdentifier != scope {
      bar.style = .editor
      bar.customizationIdentifier = scope
    }
    groups.append(
      item.creatingOptionalGroup(customizationIdentifier: key, isInDefaultCustomization: true))
  }
  bar.centerItemGroups = groups
  return flag
}
