import QuartzCore

private struct FlatList: Equatable {
  @inline(__always) func applying(to base: CATransform3D) -> CATransform3D { base }
}

@inline(__always) private func listProjection<T>(_: T?) -> FlatList { FlatList() }

/// The pivot is relative to the centre on UIKit and to the frame origin on AppKit.
struct MotionList: Equatable {
  var matrix: CGAffineTransform?
  var pivot = CGPoint.zero
  private var projection = listProjection(ExactSceneTransform?.none)

  init(_ row: ExactSceneTransform? = nil, centre: CGPoint = .zero) {
    guard let row, row.has_list != 0 else { return }
    projection = listProjection(Optional(row))
    let (a, b, c, d, x, y) = row.matrix
    matrix = CGAffineTransform(
      a: CGFloat(a), b: CGFloat(b), c: CGFloat(c), d: CGFloat(d), tx: CGFloat(x), ty: CGFloat(y))
    pivot = CGPoint(x: centre.x + CGFloat(row.pivot_x), y: centre.y + CGFloat(row.pivot_y))
  }

  var active: Bool { matrix != nil }

  func applying(to base: CATransform3D, replacing list: MotionList) -> CATransform3D {
    guard let m = list.matrix ?? matrix else { return base }
    let projected = list.matrix == nil ? projection : list.projection
    let combined = projected.applying(
      to: CATransform3DConcat(CATransform3DMakeAffineTransform(m), base))
    let pinned = CATransform3DTranslate(combined, -pivot.x, -pivot.y, 0)
    return CATransform3DConcat(pinned, CATransform3DMakeTranslation(pivot.x, pivot.y, 0))
  }

  init(sample s: [Float]) {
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
