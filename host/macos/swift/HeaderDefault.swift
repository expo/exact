@MainActor func installHeaderDefault(_ window: NSWindow, _ toolbar: NSToolbar?, _ scene: Snapshot) {
  let item = toolbar?.items.first { item in
    guard let id = UInt32(exactly: item.tag),
      let row: ExactSceneChromeItem = scene.row(id, .chromeitem)
    else { return false }
    return row.flags & (1 << 12) != 0
  }
  var button = item?.view as? NSButton
  if let item, button == nil, let image = item.image {
    let icon = NSButton(image: image, target: item.target, action: item.action)
    icon.setAccessibilityLabel(item.label)
    icon.toolTip = item.toolTip
    icon.tag = item.tag
    icon.isEnabled = item.isEnabled
    item.view = icon
    button = icon
  }
  // AppKit drops a default whose view has not joined the window yet.
  if let button, button.window !== window { window.layoutIfNeeded() }
  let cell = button?.cell as? NSButtonCell
  guard window.defaultButtonCell !== cell else { return }
  button?.bezelStyle = .rounded
  window.defaultButtonCell = cell
}
