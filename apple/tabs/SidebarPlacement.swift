import UIKit

@MainActor func preferTabSidebar(_ tabs: UITabBarController) {
  guard #available(iOS 27, *) else { return }
  let placement: UITabBarController.Sidebar.Placement =
    tabs.mode == .tabSidebar ? .sidebar : .automatic
  if tabs.sidebar.preferredPlacement != placement {
    tabs.sidebar.preferredPlacement = placement
  }
}

@MainActor func phoneSidebarAvailable(_ tabs: UITabBarController) -> Bool {
  guard #available(iOS 27, *) else { return false }
  return tabs.sidebar.isAvailable
}
