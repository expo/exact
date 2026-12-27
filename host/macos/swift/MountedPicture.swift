import AppKit

extension SessionView {
  func mountedPictureView(_ id: UInt32, in owner: NSWindow) -> NSView? {
    guard let view = views[id], view.window === owner, !view.isHiddenOrHasHiddenAncestor,
      !view.bounds.isEmpty, snapshot?.node(id) != nil
    else { return nil }
    return view
  }

  func clipboardPNG(_ id: UInt32) -> Data? {
    guard let owner = macInputWindow(self), let view = mountedPictureView(id, in: owner) else {
      return nil
    }
    return picturePixels(view)?.representation(using: .png, properties: [:])
  }
}

@MainActor func picturePixels(_ view: NSView) -> NSBitmapImageRep? {
  guard macPictureReady(view), let pixels = view.bitmapImageRepForCachingDisplay(in: view.bounds)
  else { return nil }
  view.cacheDisplay(in: view.bounds, to: pixels)
  return pixels
}
