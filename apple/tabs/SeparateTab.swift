import UIKit

/// `tabPlacement="separate"` sets the search tab apart. iOS 26 does so for every search tab. Its
/// field, if the page has one, still waits for a tap. On the rail of an iPhone Duo UIKit throws
/// when a bar takes prominence a second time, so this never clears it.
@available(iOS 18.0, *)
@MainActor func separateSearchTab(_ tabs: UITabBarController, _ scene: Snapshot, _ bar: UInt32) {
  guard #available(iOS 27.0, *), tabs.prominentTabIdentifier == nil,
    let search = tabs.tabs.first(where: { $0 is UISearchTab }),
    scene.children(bar).contains(where: {
      (scene.row($0, .tabbaritem) as ExactSceneTabBarItem?).map { $0.flags & 1 << 5 != 0 } ?? false
    })
  else { return }
  tabs.prominentTabIdentifier = search.identifier
}
