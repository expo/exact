import AppKit

func macTemplateScale(_ scene: Snapshot, _ id: UInt32) -> CGFloat? {
  guard let site: ExactSceneSite = scene.row(id, .site), site.grouped_edges & 256 == 0
  else { return nil }
  let scale = site.grouped_edges >> 14 & 3
  return scale == 0 ? nil : CGFloat(scale)
}

@MainActor func macTemplatePixels(_ host: SessionView, _ id: UInt32, _ owner: NSWindow)
  -> NSBitmapImageRep?
{
  func loaded(_ view: NSView) -> Bool {
    macPictureReady(view) && view.subviews.allSatisfy(loaded)
  }
  guard let scene = host.snapshot, let scale = macTemplateScale(scene, id),
    let view = host.views[id], view.superview == nil, !view.bounds.isEmpty, loaded(view)
  else { return nil }
  let width = ceil(view.bounds.width * scale)
  let height = ceil(view.bounds.height * scale)
  guard width <= 16384, height <= 16384, width * height <= 16_777_216,
    let pixels = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: Int(width), pixelsHigh: Int(height),
      bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
      colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
  else { return nil }
  pixels.size = view.bounds.size
  view.appearance = owner.effectiveAppearance
  view.layoutSubtreeIfNeeded()
  view.cacheDisplay(in: view.bounds, to: pixels)
  return pixels
}
