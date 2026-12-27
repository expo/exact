import AppKit

/// The cell or image box still measures the glyph. Only this view draws it.
private final class ReplacingSymbol: NSImageView {
  private var name = ""
  private var owner: (UInt32, UInt32)?
  weak var cellOwner: NSButtonCell?

  override func hitTest(_ point: NSPoint) -> NSView? { nil }
  override func isAccessibilityElement() -> Bool { false }

  func place() {
    guard let parent = superview else { return }
    let room: CGRect
    if let box = parent as? SceneImageView, let image {
      room = box.symbolRect(image.size, in: box.bounds)
    } else {
      room = cellOwner?.imageRect(forBounds: parent.bounds) ?? parent.bounds
    }
    if frame != room { frame = room }
  }

  override func resize(withOldSuperviewSize oldSize: NSSize) { place() }

  func show(_ glyph: NSImage, _ next: String, _ identity: (UInt32, UInt32)) {
    let same = owner.map { $0 == identity } ?? false
    if #available(macOS 14, *), same, name != next, window != nil,
      !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    {
      setSymbolImage(glyph, contentTransition: .replace)
    } else if !same || name != next || image?.symbolConfiguration != glyph.symbolConfiguration {
      image = glyph
    }
    (name, owner) = (next, identity)
  }
}

@MainActor func macReplacingSymbol(
  _ parent: NSView, _ cell: NSButtonCell?, _ image: NSImage?, _ name: String?,
  _ id: UInt32, _ generation: UInt32, _ tint: NSColor?
) -> Bool {
  let current = parent.subviews.first { $0 is ReplacingSymbol } as? ReplacingSymbol
  guard let image, let name else {
    current?.removeFromSuperview()
    return false
  }
  let view = current ?? ReplacingSymbol()
  if current == nil {
    view.autoresizingMask = [.width, .height]
    view.cellOwner = cell
    view.imageScaling = .scaleProportionallyUpOrDown
    parent.addSubview(view)
  }
  if view.userInterfaceLayoutDirection != parent.userInterfaceLayoutDirection {
    view.userInterfaceLayoutDirection = parent.userInterfaceLayoutDirection
  }
  if view.contentTintColor != tint { view.contentTintColor = tint }
  view.show(image, name, (id, generation))
  view.place()
  return true
}
