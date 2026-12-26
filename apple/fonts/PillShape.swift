import CoreGraphics

/// The box of a part of an inline element. Its edges are the one at the smallest y, the right, the
/// one at the largest y and the left.
struct PillShape {
  let rect: CGRect
  /// The radius of the corners at each end.
  let left: CGFloat, right: CGFloat
  let widths: [CGFloat], colors: [CGColor]

  func draw(_ fill: CGColor, in context: CGContext) {
    let outer = Self.path(rect, left, right)
    context.setFillColor(fill)
    context.addPath(outer)
    context.fillPath()
    guard widths.contains(where: { $0 > 0 }) else { return }
    let inner = CGRect(
      x: rect.minX + widths[3], y: rect.minY + widths[0],
      width: max(0, rect.width - widths[3] - widths[1]),
      height: max(0, rect.height - widths[0] - widths[2]))
    context.saveGState()
    context.addPath(outer)
    context.addPath(Self.path(inner, max(0, left - widths[3]), max(0, right - widths[1])))
    context.clip(using: .evenOdd)
    let edges: [CGRectEdge] = [.minYEdge, .maxXEdge, .maxYEdge, .minXEdge]
    for (i, edge) in edges.enumerated() where widths[i] > 0 {
      // An edge ends where the corners do.
      let band = rect.divided(atDistance: max(widths[i], left, right), from: edge).slice
      context.setFillColor(colors[i])
      context.fill(band)
    }
    context.restoreGState()
  }

  private static func path(_ rect: CGRect, _ left: CGFloat, _ right: CGFloat) -> CGPath {
    let path = CGMutablePath()
    path.move(to: CGPoint(x: rect.midX, y: rect.minY))
    let corners = [
      (rect.maxX, rect.minY, right), (rect.maxX, rect.maxY, right),
      (rect.minX, rect.maxY, left), (rect.minX, rect.minY, left),
    ]
    for (i, (x, y, radius)) in corners.enumerated() {
      let next = corners[(i + 1) % 4]
      path.addArc(
        tangent1End: CGPoint(x: x, y: y), tangent2End: CGPoint(x: next.0, y: next.1),
        radius: radius)
    }
    path.closeSubpath()
    return path
  }
}
