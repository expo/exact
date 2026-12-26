import AppKit

// The sidebar of the tabs and the first column of a split answer the same command.
@MainActor func addMacSidebarCommand(to main: NSMenu) {
  let item = macMenuSection("View", title: macMenuTitle("View"))
  main.insertItem(item, at: main.numberOfItems - 1)
  let toggle = item.submenu!.addItem(
    withTitle: macMenuTitle("Show Sidebar"),
    action: #selector(NSSplitViewController.toggleSidebar(_:)), keyEquivalent: "s")
  toggle.keyEquivalentModifierMask = [.command, .control]
}

@MainActor func macSidebarMenu(_ main: NSMenu) -> NSMenu? {
  main.items.first { $0.identifier?.rawValue == "View" }?.submenu
}
