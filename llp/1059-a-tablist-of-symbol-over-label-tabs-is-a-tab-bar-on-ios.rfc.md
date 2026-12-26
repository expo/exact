# LLP 1059: A tablist of symbol-over-label tabs is a tab bar on iOS

**Type:** RFC
**Status:** Stub; public text pending

On iOS a horizontal `role="tablist"` is presented by the shape of its tabs: tabs that are each one image or one label become a `UISegmentedControl`, tabs that are each a symbol plus a label become a `UITabBar`, and anything else stays as authored.

On iOS 26 and later, the root tablist’s `tab-bar-minimize` sets the native bar’s scroll behavior. The default is `automatic`.

On iOS 18 and later, `toolbarPlacement="sidebar-adaptable"` on the root tablist sets `UITabBarController.mode` to `.tabSidebar`. UIKit decides when a sidebar can be shown and owns its visibility. A tab keeps its `UITab` and its navigation stack by node while tabs beside it come, go or move, so an open sidebar and an open screen stay. `TabBar.adaptive` carries the request. Only an app that names the placement links `SidebarTabs.swift`. On macOS the same tabs are the source list of an `NSSplitViewController`, the row in the page is covered, and the scene is the content item, so its viewport is the width beside the list. The list never owns the selection: a click or an arrow key presses the tab, and the list follows the published `TabBarItem`, so a refused press changes nothing. Only an app that names the placement links `TabSidebar.swift`. Without the placement the Mac draws the authored row. A host without a native sidebar refuses the literal word, and a value that follows `page.platform` names it for iOS and macOS.

The visible text of a tab is its title, and an `aria-label` is only its accessibility label. `TabBarItem.flags` says whether a tab is inert, by itself or through an ancestor. An inert tab stays visible in its place. UIKit has no setting that takes a tab out of accessibility, so `InertTabs.swift` hides the views that UIKit draws for it, which it finds by the frame of the tab, or by the label in the floating bar of an iPad; only an app with `inert` links it. AppKit has none for a row either, so the source list leaves inert rows out of its accessibility children and rows, and an arrow key passes them.

Its public text has not been written. Cite it by number, and do not rely on content it does not yet have.
