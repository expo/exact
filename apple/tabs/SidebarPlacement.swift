import UIKit

@MainActor func preferTabSidebar(_ tabs: UITabBarController) {
  guard #available(iOS 27, *) else { return }
  let placement: UITabBarController.Sidebar.Placement =
    tabs.mode == .tabSidebar ? .sidebar : .automatic
  if tabs.sidebar.preferredPlacement != placement {
    tabs.sidebar.preferredPlacement = placement
  }
}

@MainActor func phoneSidebarAvailable(_ tabs: UITabBarController, sample: UInt8) -> Bool {
  if sample != 0 { return sample == 2 }
  guard #available(iOS 27, *) else { return false }
  return tabs.sidebar.isAvailable
}

@available(iOS 18.0, *)
extension SessionView {
  @available(iOS 27, *)
  func tabBarController(
    _ tabs: UITabBarController, sidebarAvailabilityDidChange sidebar: UITabBarController.Sidebar
  ) {
    reportTabOwners(self, tabs)
    refreshSidebarContent(self, tabs)
    reportTabPresentation(self)
  }
}

@inline(__always) private func reportTabOwners(_: some UIView, _: UITabBarController) {}
@inline(__always) private func refreshSidebarContent(_: some UIView, _: UITabBarController) {}
@inline(__always) private func reportTabPresentation(_: some UIView) {}
