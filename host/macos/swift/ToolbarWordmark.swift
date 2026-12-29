/// Only windows built with wordmarks need to remember a pending load.
class MacToolbarState: NSObject {
  fileprivate var page: UInt32?
  fileprivate var wordmark: MacWordmark?
  fileprivate var wordmarkTitle = ""

  @MainActor fileprivate func wordmarkChanged(
    _ scene: Snapshot, _ revision: Revision, _ renamedOrMoved: Bool
  ) -> Bool {
    guard let page,
      renamedOrMoved || !revision.images.isEmpty || !revision.headings.isEmpty
        || !revision.roles.isEmpty
        || revision.removals.contains(where: {
          $0.table == SceneTable.imagesource.rawValue || $0.table == SceneTable.heading.rawValue
            || $0.table == SceneTable.authored.rawValue
        })
    else { return false }
    return macWordmarkSource(scene, page) != wordmark?.source
  }
}

private final class MacWordmark {
  let source: String
  let previousTitle: String
  let visibility: NSWindow.TitleVisibility
  var item: NSToolbarItem?

  init(_ source: String, _ old: MacWordmark?, _ window: NSWindow) {
    self.source = source
    previousTitle = old?.previousTitle ?? window.title
    visibility = old?.visibility ?? window.titleVisibility
  }
}

@MainActor private func macWordmarkSource(_ scene: Snapshot, _ route: UInt32) -> String? {
  guard let row: ExactSceneChrome = scene.row(route, .chrome),
    row.header != 0, row.bar != 2, row.title_mode == 0
  else { return nil }
  for group in scene.children(row.header) where !scene.displayNone(group) {
    let pair = scene.children(group)
    guard pair.count == 2, !pair.contains(where: scene.displayNone),
      scene.node(pair[0])?.kind == SceneKind.image.rawValue,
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
  owner.page = tabs.isEmpty ? page : nil
  guard let page = owner.page, let source = macWordmarkSource(scene, page) else {
    if let old {
      owner.wordmark = nil
      window.titleVisibility = old.visibility
      if window.title == owner.wordmarkTitle { window.title = old.previousTitle }
      owner.wordmarkTitle = ""
    }
    return tabs
  }
  let title = scene.sideText(page, .chrome)
  owner.wordmarkTitle = title
  if let old, old.source == source {
    guard let item = old.item else { return [] }
    item.label = title
    window.titleVisibility = .hidden
    return [item]
  }
  let mark = MacWordmark(source, old, window)
  window.titleVisibility = mark.visibility
  let scale = window.backingScaleFactor
  let pixels = CGSize(width: max(96, window.frame.width) * scale, height: 24 * scale)
  macWindowImages(host).loader.loadBundledAsset(source, pixels: pixels) {
    [weak mark, weak owner, weak host] result in
    guard let mark, case .success(let loaded) = result else { return }
    let item = NSToolbarItem(itemIdentifier: .init("exact.wordmark.\(source)"))
    item.visibilityPriority = .low
    item.label = title
    let size = CGSize(width: 24 * loaded.natural.width / loaded.natural.height, height: 24)
    let image = NSImage(cgImage: loaded.cgImage, size: size)
    image.isTemplate = true
    let view = NSImageView(image: image)
    view.contentTintColor = .labelColor
    view.setAccessibilityElement(false)
    item.view = view
    mark.item = item
    // A cache hit finishes before assignment. Only a later completion needs another projection.
    if owner?.wordmark === mark, let host { refreshDialogToolbar(host) }
  }
  owner.wordmark = mark
  guard let item = mark.item else { return [] }
  window.titleVisibility = .hidden
  return [item]
}
