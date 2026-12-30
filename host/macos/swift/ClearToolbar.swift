/// AppKit keeps these settings on the window across toolbar replacements.
@MainActor private final class WindowBarAppearance {
  static let key = unsafeBitCast(WindowBarAppearance.self, to: UnsafeRawPointer.self)
  let background: NSColor
  let transparent: Bool
  let title: String
  var heading: String?
  let separator: NSTitlebarSeparatorStyle

  init(_ window: NSWindow) {
    background = window.backgroundColor
    transparent = window.titlebarAppearsTransparent
    title = window.title
    separator = window.titlebarSeparatorStyle
  }

  func apply(_ window: NSWindow, clear: Bool, color: NSColor? = nil) {
    let fill = color ?? background
    let seeThrough = clear || transparent
    let line = clear ? .none : separator
    if window.backgroundColor != fill { window.backgroundColor = fill }
    if window.titlebarAppearsTransparent != seeThrough {
      window.titlebarAppearsTransparent = seeThrough
    }
    if window.titlebarSeparatorStyle != line { window.titlebarSeparatorStyle = line }
  }
}

@MainActor private func applyClearToolbar(
  _ host: SessionView, _ window: NSWindow, _ scene: Snapshot, _ routes: Set<UInt32>
) {
  let key = WindowBarAppearance.key
  let saved = objc_getAssociatedObject(window, key) as? WindowBarAppearance
  guard routes.count == 1, let route = routes.first,
    let chrome: ExactSceneChrome = scene.row(route, .chrome), chrome.mode == 3
  else {
    if let saved {
      saved.apply(window, clear: false)
      if window.title == saved.heading { window.title = saved.title }
      objc_setAssociatedObject(window, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    return
  }
  let original = saved ?? WindowBarAppearance(window)
  if saved == nil {
    objc_setAssociatedObject(window, key, original, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  var color: NSColor?
  if let paint: ExactScenePaint = scene.row(route, .paint),
    paint.background_light & 255 == 255, paint.background_dark & 255 == 255
  {
    color = macCaptionColor(paint.background_light, paint.background_dark)
  }
  original.apply(window, clear: true, color: color)
  if window === host.window, window.windowController == nil,
    snapshotDocumentTitle(host, scene).isEmpty
  {
    let heading = scene.sideText(route, .chrome)
    let title = heading.isEmpty ? original.title : heading
    original.heading = title
    if window.title != title { window.title = title }
  }
}
