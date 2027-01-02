import QuartzCore

/// The pivot is relative to the centre on UIKit and to the frame origin on AppKit.
struct MotionList: Equatable {
  var matrix: CGAffineTransform?
  private struct Tilt: Equatable {
    let degrees: Float
    let inverseDistance: Float
    let aboutX: Bool
  }
  private var tilt: Tilt?
  var pivot = CGPoint.zero

  init(_ row: ExactSceneTransform? = nil, centre: CGPoint = .zero) {
    guard let row, row.has_list != 0 else { return }
    let (a, b, c, d, x, y) = row.matrix
    if row.has_list == 2 || row.has_list == 3 {
      tilt = Tilt(degrees: a, inverseDistance: b, aboutX: row.has_list == 3)
    } else {
      matrix = CGAffineTransform(
        a: CGFloat(a), b: CGFloat(b), c: CGFloat(c), d: CGFloat(d), tx: CGFloat(x), ty: CGFloat(y))
    }
    pivot = CGPoint(x: centre.x + CGFloat(row.pivot_x), y: centre.y + CGFloat(row.pivot_y))
  }

  var active: Bool { matrix != nil || tilt != nil }

  /// `list` takes the place of this one's functions and keeps its pivot.
  func applying(to base: CATransform3D, replacing list: MotionList) -> CATransform3D {
    let functions: CATransform3D
    let shown = list.active ? list : self
    if let m = shown.matrix {
      functions = CATransform3DMakeAffineTransform(m)
    } else if let tilt = shown.tilt {
      var camera = CATransform3DIdentity
      camera.m34 = -CGFloat(tilt.inverseDistance)
      functions = CATransform3DRotate(
        camera, CGFloat(tilt.degrees) * .pi / 180, tilt.aboutX ? 1 : 0, tilt.aboutX ? 0 : 1, 0)
    } else {
      return base
    }
    let combined = CATransform3DConcat(functions, base)
    let pinned = CATransform3DTranslate(combined, -pivot.x, -pivot.y, 0)
    var placed = CATransform3DConcat(pinned, CATransform3DMakeTranslation(pivot.x, pivot.y, 0))
    // Core Animation would pass a sibling through a box that leaves the plane of its parent. CSS
    // draws the box as a flat picture in its place among them.
    (placed.m13, placed.m23, placed.m33, placed.m43) = (0, 0, 1, 0)
    return placed
  }

  /// A time and a matrix, or a time, an angle, an inverse distance and 1 for a turn about X.
  init(sample s: [Float]) {
    guard s.count == 7 else {
      tilt = Tilt(degrees: s[1], inverseDistance: s[2], aboutX: s[3] != 0)
      return
    }
    let v = s.map(CGFloat.init)
    matrix = CGAffineTransform(a: v[1], b: v[2], c: v[3], d: v[4], tx: v[5], ty: v[6])
  }

  init(samples: [[Float]], progress: Double) {
    guard let last = samples.last else { return }
    let p = Float(progress)
    guard let i = samples.firstIndex(where: { $0[0] >= p }) else {
      self = MotionList(sample: last)
      return
    }
    let a = samples[max(0, i - 1)]
    let b = samples[i]
    let t = i == 0 ? 0 : (p - a[0]) / (b[0] - a[0])
    self = MotionList(sample: zip(a, b).map { $0 + ($1 - $0) * t })
  }
}

func boxListMatrix(_ row: ExactSceneTransform, _ base: CATransform3D) -> CATransform3D {
  MotionList(row).applying(to: base, replacing: MotionList())
}
