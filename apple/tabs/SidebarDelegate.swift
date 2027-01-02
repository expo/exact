import UIKit

// The sidebar has one delegate. Menus, visibility and availability share it.
@available(iOS 18.0, *)
extension SessionView: UITabBarController.Sidebar.Delegate {}
