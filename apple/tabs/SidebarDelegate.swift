import UIKit

@available(iOS 18.0, *)
extension SessionView: UITabBarController.Sidebar.Delegate {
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
@inline(__always) func reportTabPresentation(_: some UIView) {}
