import UIKit

struct TabPolicy: Equatable {
  let scope: String
  let key: String
  let placement: String

  init(_ fields: (String, String, String)) {
    (scope, key, placement) = fields
  }

  func sameDestination(as other: Self?, search: Bool) -> Bool {
    scope == other?.scope && (search || key == other?.key)
  }
}

@available(iOS 18.0, *)
@MainActor func editableTab(
  _ host: TabBarHost, _ controller: UITabBarController, _ spec: TabBarHost.ItemSpec,
  _ title: String, _ image: UIImage?, _ page: UIViewController
) -> UITab? {
  guard let policy = spec.policy else { return nil }
  // Keep authored keys disjoint from the reserved UISearchTab identifier.
  let tab = UITab(title: title, image: image, identifier: "exact.destination.\(policy.key)") { _ in
    page
  }
  let words = policy.placement.split(separator: " ")
  switch words.first {
  case "fixed": tab.preferredPlacement = .fixed
  case "optional": tab.preferredPlacement = .optional
  case "movable": tab.preferredPlacement = .movable
  case "pinned": tab.preferredPlacement = .pinned
  case "sidebar-only": tab.preferredPlacement = .sidebarOnly
  default: tab.preferredPlacement = .default
  }
  tab.isHiddenByDefault = words.contains("hidden-by-default")
  tab.allowsHiding = tab.isHiddenByDefault || words.contains("hideable")
  return tab
}
