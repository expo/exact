// Dashes along an outline that changes, or with an offset that does. Core
// Animation cuts them on the layer of the shape, so a new offset is one number
// and draws no new geometry.
import QuartzCore

extension VectorShape {
  /// The offset in dash units. A whole number of periods changes no pixel, so
  /// a large offset keeps its precision without them.
  func phase(_ offset: CGFloat) -> CGFloat {
    guard offset.isFinite else { return 0 }
    let period = dashes.reduce(0, +)
    return abs(offset) <= runtimeMaxCoord || period <= 0
      ? offset : offset.truncatingRemainder(dividingBy: period)
  }
}

extension VectorNode {
  /// The record keeps a dash list only when its outline or offset is bound.
  var dashed: Bool { shape?.dashes.isEmpty == false }

  /// Core Animation measures dashes along a coarse flattening of the path. The
  /// layer holds an outline 64 times its size, as the record cuts static
  /// dashes, and its transform takes the factor back.
  var reduced: CGAffineTransform {
    CGAffineTransform(scaleX: 1 / dashScale, y: 1 / dashScale)
      .concatenating(transform ?? .identity)
  }
}

extension CGPath {
  var enlarged: CGPath? {
    var up = CGAffineTransform(scaleX: dashScale, y: dashScale)
    return copy(using: &up)
  }

  /// The length of all subpaths together, closing lines included.
  var length: CGFloat {
    func line(_ a: CGPoint, _ b: CGPoint) -> CGFloat { hypot(b.x - a.x, b.y - a.y) }
    func middle(_ a: CGPoint, _ b: CGPoint) -> CGPoint {
      CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2)
    }
    func curve(_ a: CGPoint, _ b: CGPoint, _ c: CGPoint, _ d: CGPoint, _ depth: Int) -> CGFloat {
      let (chord, sides) = (line(a, d), line(a, b) + line(b, c) + line(c, d))
      if depth == 0 || sides - chord <= sides / 1000 { return (chord + sides) / 2 }
      let (ab, bc, cd) = (middle(a, b), middle(b, c), middle(c, d))
      let (left, right) = (middle(ab, bc), middle(bc, cd))
      let centre = middle(left, right)
      return curve(a, ab, left, centre, depth - 1) + curve(centre, right, cd, d, depth - 1)
    }
    var (total, at, start) = (CGFloat(0), CGPoint.zero, CGPoint.zero)
    // A record has no quadratic segments.
    applyWithBlock { element in
      let p = element.pointee.points
      switch element.pointee.type {
      case .moveToPoint: (at, start) = (p[0], p[0])
      case .addLineToPoint:
        total += line(at, p[0])
        at = p[0]
      case .addCurveToPoint:
        total += curve(at, p[0], p[1], p[2], 16)
        at = p[2]
      default:
        total += line(at, start)
        at = start
      }
    }
    return total
  }
}

extension CAShapeLayer {
  /// One dash unit in the units of the layer: a user unit, or with `pathLength`
  /// a share of the outline.
  private(set) var dashUnit: CGFloat {
    get { value(forKey: "exactDashUnit") as? CGFloat ?? dashScale }
    set { setValue(newValue, forKey: "exactDashUnit") }
  }

  /// Measures an outline and cuts the dashes of a shape along it. Returns
  /// false for one with too many dashes, which stays hidden.
  @discardableResult
  func dash(_ s: VectorShape, along outline: CGPath) -> Bool {
    guard !s.dashes.isEmpty else {
      lineDashPattern = nil
      return true
    }
    lineWidth = s.width * dashScale
    let length = outline.length
    let periods = (s.pathLength ?? length) / s.dashes.reduce(0, +)
    guard periods * CGFloat(s.dashes.count) <= maxComputedDashes else {
      path = CGMutablePath()
      return false
    }
    path = outline.enlarged
    // The margin keeps rounding from starting the next dash at the very end of the outline.
    let share = length > 0 ? s.pathLength.map { length * 1.00001 / $0 } : nil
    dashUnit = dashScale * (share ?? 1)
    // A stroke whose dashes have no length is solid (SVG 2 §13.5.4).
    let solid = s.pathLength != nil && length == 0
    lineDashPattern = solid ? nil : s.dashes.map { NSNumber(value: Double($0 * dashUnit)) }
    lineDashPhase = s.phase(s.dashOffset) * dashUnit
    return true
  }
}
