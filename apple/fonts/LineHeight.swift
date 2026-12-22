import UIKit

extension PlainTypographyLabel {
  override class var layerClass: AnyClass { ParagraphLayer.self }
}

@MainActor func clipsTextInk(_ host: SessionView, _ id: UInt32) -> Bool {
  host.snapshot?.row(id, .cliprect) as ExactSceneClipRect? != nil
}

// Negative leading can put ink outside the first or last line. Center a
// taller raster on the same bounds so layout, hit tests and paint stay put.
private final class ParagraphLayer: CALayer {
  override func display() {
    MainActor.assumeIsolated {
      guard let label = delegate as? PlainTypographyLabel, !bounds.isEmpty,
        let height = label.lineHeight
      else { return super.display() }
      let baseline = typographyBaseline(label.font, height)
      let extra = max(label.font.ascender - baseline, baseline - label.font.descender - height)
      guard extra > 0 else { return super.display() }
      let rect = bounds.insetBy(dx: 0, dy: -ceil(extra * contentsScale) / contentsScale)
      let format = UIGraphicsImageRendererFormat(for: label.traitCollection)
      format.scale = contentsScale
      format.preferredRange = .standard
      contentsGravity = .left
      contents =
        UIGraphicsImageRenderer(bounds: rect, format: format).image { _ in
          label.drawText(in: bounds)
        }.cgImage
    }
  }
}
