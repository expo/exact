import UIKit

@inline(__always) private func phoneSidebarAvailable(_: some UIViewController, sample: UInt8)
  -> Bool
{ false }

@available(iOS 18.0, *)
@MainActor func canHostTabSidebar(_ tabs: UITabBarController) -> Bool {
  tabs.traitCollection.userInterfaceIdiom == .pad || phoneSidebarAvailable(tabs, sample: 0)
}

@available(iOS 18.0, *)
@MainActor func showsTabSidebar(_ tabs: UITabBarController) -> Bool {
  tabs.mode != .tabBar && canHostTabSidebar(tabs)
    && !tabs.sidebar.isHidden
}

// The sidebar has one delegate. A visibility change can affect both input and geometry.
@available(iOS 18.0, *)
extension SessionView {
  func tabBarController(
    _ tabs: UITabBarController, sidebarVisibilityWillChange sidebar: UITabBarController.Sidebar,
    animator: any UITabBarController.Sidebar.Animating
  ) {
    syncSidebarVisibility(self)
    animator.addCompletion { [weak self] in
      guard let self else { return }
      syncSidebarVisibility(self)
      reportTabPresentation(self)
    }
  }
}

@inline(__always) private func syncSidebarVisibility(_: some UIView) {}
@inline(__always) private func reportTabPresentation(_: some UIView) {}
