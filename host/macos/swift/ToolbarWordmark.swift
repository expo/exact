/// Only windows built with wordmarks need to remember a pending load.
class MacToolbarState: NSObject {
  fileprivate var wordmark: MacWordmark?
}

private final class MacWordmark: NSToolbarItem {
  var source = ""
  var previousTitle = ""
  var visibility: NSWindow.TitleVisibility = .visible
}

@MainActor private func macWordmarkSource(_ scene: Snapshot, _ route: UInt32) -> String? {
  guard let row: ExactSceneChrome = scene.row(route, .chrome),
    row.header != 0, row.bar != 2, row.title_mode == 0
  else { return nil }
  for group in scene.children(row.header) where !scene.displayNone(group) {
    let pair = scene.children(group)
    guard pair.count == 2, !pair.contains(where: scene.displayNone),
      scene.row(pair[1], .heading) as ExactSceneHeading? != nil,
      scene.row(pair[0], .label) as ExactSceneLabel? != nil, scene.name(pair[0]).isEmpty
    else { continue }
    let source = scene.sideText(pair[0], .imagesource)
    if source.hasPrefix("assets/") { return source }
  }
  return nil
}

@MainActor private func macTitleItems(
  _ host: SessionView, _ scene: Snapshot, _ window: NSWindow, _ owner: MacToolbarHost,
  _ routes: Set<UInt32>, _ tabs: [NSToolbarItem]
) -> [NSToolbarItem] {
  let old = owner.wordmark
  let page =
    scene.entries.last { $0.node != 0 && routes.contains($0.node) }?.node
    ?? (routes.contains(0)
      ? scene.all.first {
        (scene.row($0, .chrome) as ExactSceneChrome?)?.header ?? 0 != 0
          && scene.showsOutsideStack($0)
      } : nil)
  guard tabs.isEmpty, let page, let source = macWordmarkSource(scene, page) else {
    if let old {
      owner.wordmark = nil
      window.titleVisibility = old.visibility
      if window.title == old.label { window.title = old.previousTitle }
    }
    return tabs
  }
  let title = scene.sideText(page, .chrome)
  let previous = window.title
  if !title.isEmpty, previous != title { window.title = title }
  if let old, old.source == source {
    old.label = title
    if old.view == nil { return [] }
    window.titleVisibility = .hidden
    return [old]
  }
  let item = MacWordmark(itemIdentifier: .init("exact.wordmark"))
  item.previousTitle = old?.previousTitle ?? previous
  item.visibility = old?.visibility ?? window.titleVisibility
  item.visibilityPriority = .low
  item.label = title
  item.source = source
  window.titleVisibility = item.visibility
  let scale = window.backingScaleFactor
  let pixels = CGSize(width: max(96, window.frame.width) * scale, height: 24 * scale)
  macWindowImages(host).loader.loadBundledAsset(source, pixels: pixels) {
    [weak item, weak owner, weak host] result in
    guard let item, case .success(let loaded) = result else { return }
    let size = CGSize(width: 24 * loaded.natural.width / loaded.natural.height, height: 24)
    let image = NSImage(cgImage: loaded.cgImage, size: size)
    image.isTemplate = true
    let view = NSImageView(image: image)
    view.contentTintColor = .labelColor
    view.setAccessibilityElement(false)
    item.view = view
    // A cache hit finishes before assignment. Only a later completion needs another projection.
    if owner?.wordmark === item, let host { refreshDialogToolbar(host) }
  }
  owner.wordmark = item
  if item.view == nil { return [] }
  window.titleVisibility = .hidden
  return [item]
}
