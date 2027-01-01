@MainActor private func macClearToolbarTitle(_ host: SessionView, _ scene: Snapshot) -> String {
  let title = stringBytes { exact_snapshot_title(scene.raw, $0) }
  // The scene can already carry the sheet's title before AppKit attaches its window.
  guard !title.isEmpty, host.routeSheets.front != nil || host.routeSheets.transitioning,
    let window = host.window, objc_getAssociatedObject(window, WindowBarAppearance.key) != nil
  else { return title }
  let entries = scene.entries
  let routes = host.routeRoots.toolbarRoutes
  guard entries.contains(where: { $0.modal_group != 0 && !routes.contains($0.node) }),
    let page = entries.last(where: { routes.contains($0.node) })
  else { return title }

  struct VisitTitle {
    let visit: UInt64
    var text = ""
  }
  var choice = VisitTitle(visit: page.visit)
  withUnsafeMutablePointer(to: &choice) { pointer in
    exact_snapshot_visit_titles(scene.raw, pointer) { context, visit, bytes, count in
      let result = context!.assumingMemoryBound(to: VisitTitle.self)
      if result.pointee.visit == visit, let bytes {
        result.pointee.text = String(
          decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
      }
    }
  }
  return choice.text
}
