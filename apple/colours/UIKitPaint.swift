@MainActor private func resolvedPaint(
  _ host: SessionView, _ snapshot: Snapshot, _ node: UInt32, _ name: String
) -> (UInt32, UInt32)? {
  let colour: UIColor
  if name == "tintColor" {
    if let tint = scopedPaintTint(snapshot, node) { return tint }
    colour = host.window?.tintColor ?? host.tintColor ?? .systemBlue
  } else if let system = backdropColour(name) {
    colour = system
  } else {
    return nil
  }
  func rgba(_ style: UIUserInterfaceStyle) -> UInt32? {
    let traits = UITraitCollection(traitsFrom: [
      host.traitCollection, UITraitCollection(userInterfaceStyle: style),
    ])
    let resolved = colour.resolvedColor(with: traits)
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
      let c = resolved.cgColor.converted(to: space, intent: .defaultIntent, options: nil)?
        .components,
      c.count == 4
    else { return nil }
    return paintRGBA(c[0], c[1], c[2], c[3])
  }
  guard let light = rgba(.light), let dark = rgba(.dark) else { return nil }
  return (light, dark)
}

private func scopedPaintTint<T>(_: T, _: UInt32) -> (UInt32, UInt32)? { nil }

@MainActor func applyPlatformFill(
  _ host: SessionView, _ snapshot: Snapshot?, _ id: UInt32, _ paint: inout ExactScenePaint
) {
  if let snapshot, let pair = platformPair(host, snapshot, id, false) {
    (paint.background_light, paint.background_dark) = pair
  }
}

extension SessionView {
  override func tintColorDidChange() {
    super.tintColorDidChange()
    needsAppearanceRefresh = true
    setNeedsLayout()
  }
}
