import QuartzCore

// A radial bottom layer, and the layers above it as its sublayers (LLP 1066).
@MainActor func paintLayers(
  _ bottom: CAGradientLayer, _ row: ExactSceneLinearGradient, dark: Bool
) {
  bottom.type = row.radial & 1 == 0 ? .axial : .radial
  let count = Int(row.above_count)
  while let layers = bottom.sublayers, layers.count > count {
    layers[count].removeFromSuperlayer()
  }
  while bottom.sublayers?.count ?? 0 < count { bottom.addSublayer(CAGradientLayer()) }
  withUnsafeBytes(of: row.above) { bytes in
    let above = bytes.bindMemory(to: ExactSceneGradientLayer.self)
    for case (let index, let layer as CAGradientLayer) in (bottom.sublayers ?? []).enumerated() {
      let source = above[index]
      layer.type = row.radial >> (index + 1) & 1 == 0 ? .axial : .radial
      layer.startPoint = CGPoint(x: CGFloat(source.start_x), y: CGFloat(source.start_y))
      layer.endPoint = CGPoint(x: CGFloat(source.end_x), y: CGFloat(source.end_y))
      layer.paint(dark ? source.dark : source.light)
    }
  }
}

/// Every layer fills the box and clips to its corners. A mask on the bottom one clips the rest.
@MainActor func placeLayers(_ bottom: CAGradientLayer) {
  for layer in bottom.sublayers ?? [] {
    layer.frame = bottom.bounds
    layer.contentsScale = bottom.contentsScale
    layer.cornerRadius = bottom.cornerRadius
    layer.maskedCorners = bottom.maskedCorners
    layer.cornerCurve = bottom.cornerCurve
  }
}
