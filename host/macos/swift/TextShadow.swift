import AppKit

// The background and borders stay on the view. Only the glyph bitmap casts the shadow.
private final class MacShadowInk: CALayer {}

@MainActor func macShadowInk(_ text: SceneBitmapView) -> CALayer? {
  text.layer?.sublayers?.first { $0 is MacShadowInk }
}

@MainActor func applyMacTextShadow(_ view: NSView, _ node: ExactSceneNode, _ snapshot: Snapshot) {
  guard node.kind == SceneKind.text.rawValue,
    let text = (view as? SceneLinkTextView)?.textView ?? (view as? SceneBitmapView),
    let layer = text.layer
  else { return }
  let id = node.node
  let label = text as? SceneTextView
  let reader = label.flatMap { MacParagraph.reader($0) }
  let old = macShadowInk(text)
  let existing = reader?.layer ?? label?.trimInk
  guard snapshot.row(id, .boxshadow) as ExactSceneBoxShadow? != nil,
    let spec = ShadowWire.decode(snapshot.sideText(id, .boxshadow))?.first(where: \.glyph)
  else {
    existing?.shadowOpacity = 0
    if let old {
      old.removeFromSuperlayer()
      text.invalidateDisplay()
    }
    return
  }
  let ink: CALayer
  if let existing {
    old?.removeFromSuperlayer()
    ink = existing
  } else if let old {
    ink = old
  } else {
    ink = MacBoxBorder.suppress(MacShadowInk())
    ink.frame = layer.bounds
    ink.autoresizingMask = [.layerWidthSizable, .layerHeightSizable]
    layer.addSublayer(ink)
    layer.contents = nil
    text.invalidateDisplay()
  }
  ink.shadowColor = packedCGColor(macViewIsDark(text) ? spec.darkRgba : spec.lightRgba)
  ink.shadowOffset = CGSize(width: CGFloat(spec.offsetX), height: -CGFloat(spec.offsetY))
  ink.shadowRadius = CGFloat(spec.blur)
  ink.shadowOpacity = 1
}
