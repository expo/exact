import QuartzCore

/// The compiler has normalized lengths to points, angles to degrees and both
/// axes of translate and scale. Keep the arguments until the last composition.
private enum ListFunction: Equatable {
  case translate(CGPoint)
  case scale(CGPoint)
  case skew(CGPoint)
  case turn(CGFloat)
  case matrix(CGAffineTransform)

  static func read(_ text: String) -> [Self] {
    if text == "none" { return [] }
    return text.split(separator: ")").compactMap { part in
      let fields = part.split(separator: "(")
      guard fields.count == 2 else { return nil }
      let args = fields[1].split(separator: ",").compactMap {
        Double($0.trimmingCharacters(in: CharacterSet(charactersIn: " pxdeg")))
      }
      guard let x = args.first else { return nil }
      let point = CGPoint(x: x, y: args.count > 1 ? args[1] : 0)
      switch fields[0].trimmingCharacters(in: .whitespaces) {
      case "translate": return .translate(point)
      case "scale": return .scale(point)
      case "rotate": return .turn(x)
      case "skew", "skewX": return .skew(point)
      case "skewY": return .skew(CGPoint(x: 0, y: x))
      case "matrix" where args.count == 6:
        return .matrix(.init(a: x, b: args[1], c: args[2], d: args[3], tx: args[4], ty: args[5]))
      default: return nil
      }
    }
  }

  var neutral: Self {
    switch self {
    case .translate: return .translate(.zero)
    case .turn: return .turn(0)
    case .scale: return .scale(CGPoint(x: 1, y: 1))
    case .skew: return .skew(.zero)
    case .matrix: return .matrix(.identity)
    }
  }

  var affine: CGAffineTransform {
    switch self {
    case .translate(let p): return .init(translationX: p.x, y: p.y)
    case .scale(let p): return .init(scaleX: p.x, y: p.y)
    case .turn(let a): return .init(rotationAngle: a * .pi / 180)
    case .skew(let p):
      return .init(a: 1, b: tan(p.y * .pi / 180), c: tan(p.x * .pi / 180), d: 1, tx: 0, ty: 0)
    case .matrix(let m): return m
    }
  }

  func between(_ other: Self, _ t: CGFloat) -> Self {
    func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + t * (b - a) }
    func pair(_ a: CGPoint, _ b: CGPoint) -> CGPoint {
      CGPoint(x: mix(a.x, b.x), y: mix(a.y, b.y))
    }
    switch (self, other) {
    case (.translate(let a), .translate(let b)): return .translate(pair(a, b))
    case (.scale(let a), .scale(let b)): return .scale(pair(a, b))
    case (.skew(let a), .skew(let b)): return .skew(pair(a, b))
    case (.turn(let a), .turn(let b)): return .turn(mix(a, b))
    default:
      // CSS Transforms 1, interpolation of 2D matrices. Only matrix()
      // uses the shortest arc. A rotate() keeps every authored turn.
      func parts(_ m: CGAffineTransform) -> (angle: CGFloat, shear: CGFloat, scale: CGPoint)? {
        let det = m.a * m.d - m.b * m.c
        guard det != 0 else { return nil }
        let sx = hypot(m.a, m.b) * (det < 0 && m.a < m.d ? -1 : 1)
        return (
          atan2(m.b / sx, m.a / sx), (m.a * m.c + m.b * m.d) / det,
          CGPoint(x: sx, y: det / sx)
        )
      }
      let a = affine
      let b = other.affine
      guard let u = parts(a), let v = parts(b) else { return t < 0.5 ? self : other }
      var delta = v.angle - u.angle
      if delta >= .pi { delta -= 2 * .pi }
      if delta < -.pi { delta += 2 * .pi }
      let angle = u.angle + t * delta
      let s = sin(angle)
      let c = cos(angle)
      let k = mix(u.shear, v.shear)
      let scale = pair(u.scale, v.scale)
      return .matrix(
        .init(
          a: c * scale.x, b: s * scale.x, c: (c * k - s) * scale.y,
          d: (s * k + c) * scale.y, tx: mix(a.tx, b.tx), ty: mix(a.ty, b.ty)))
    }
  }
}

// TransitionTiming compares the actual starting value when deciding whether
// a change is a reversal. The previous target may already have been interrupted.
private final class ListValue: NSObject {
  let functions: [ListFunction]

  init(_ functions: [ListFunction]) { self.functions = functions }

  override func isEqual(_ object: Any?) -> Bool {
    (object as? ListValue)?.functions == functions
  }
}

private struct ListPath {
  let clock: CABasicAnimation
  let hold: Bool
  let from: [ListFunction]
  let to: [ListFunction]
  var base: CATransform3D
  var pivot: MotionList

  func sample(_ progress: Double) -> [ListFunction] {
    if hold || progress == 0 { return from }
    if progress == 1 { return to }
    let start = from.isEmpty ? to.map(\.neutral) : from
    let end = to.isEmpty ? from.map(\.neutral) : to
    return zip(start, end).map { $0.between($1, progress) }
  }
}

@MainActor func listTarget(_ scene: Snapshot, _ node: UInt32) -> String {
  stringBytes {
    exact_snapshot_side_text(scene.raw, SceneTable.transform.rawValue, UInt64(node), $0)
  }
}

@MainActor func transitionList(
  _ layer: CALayer, _ row: ExactSceneTransform, _ scene: Snapshot?, _ base: CATransform3D,
  _ centre: CGPoint, _ start: Double?, _ still: Bool, _ reduced: Bool, _ mirrors: [CALayer],
  _ observe: (CAAnimation) -> Void
) {
  guard let scene, row.has_list != 0 else { return }
  let key = "exact.transform"
  let target = listTarget(scene, row.node)
  let old = layer.value(forKey: "exactFunctions") as? String
  layer.setValue(target, forKey: "exactFunctions")
  let timing = row.rotate_timing
  func cancel() {
    layer.removeAnimation(forKey: key)
    for shadow in mirrors { shadow.removeAnimation(forKey: key) }
  }
  guard !reduced, !timing.disabled else { return cancel() }
  guard let old else { return }
  let pivot = MotionList(row, centre: centre)
  let running = layer.animation(forKey: key)
  let last = running?.value(forKey: "exactPath") as? ListPath
  var path: ListPath
  let track: CAKeyframeAnimation
  if old == target {
    // A new box size can move the pivot while the list keeps its clock.
    guard let last, last.pivot != pivot || !CATransform3DEqualToTransform(last.base, base),
      let copy = running?.copy() as? CAKeyframeAnimation
    else { return }
    path = last
    path.pivot = pivot
    path.base = base
    copy.delegate = nil
    track = copy
  } else {
    guard !still, timing.duration + timing.delay > 0 else { return cancel() }
    let now = start ?? layer.convertTime(CACurrentMediaTime(), from: nil)
    let from: [ListFunction]
    if let last, let running {
      last.clock.beginTime = running.beginTime
      from = last.sample(running.beginTime == 0 ? 0 : last.clock.motionProgress(at: now))
    } else {
      from = ListFunction.read(old)
    }
    let to = ListFunction.read(target)
    let clock = timing.animation(
      "transform", from: ListValue(from), to: ListValue(to), now: now, replacing: last?.clock)
    guard clock.duration > 0, from != to else { return cancel() }
    if timing.duration == 0 { clock.beginTime = now }
    path = ListPath(
      clock: clock, hold: timing.duration == 0, from: from, to: to, base: base, pivot: pivot)
    track = CAKeyframeAnimation(keyPath: "transform")
    track.duration = clock.duration
    track.beginTime = start == nil && timing.delay == 0 ? 0 : clock.beginTime
    track.fillMode = .backwards
  }
  track.setValue(path, forKey: "exactPath")
  let clock = path.clock
  // Include each quarter and bound the cost of long transitions.
  let count = path.hold ? 1 : 4 * Int(min(180, max(15, ceil(clock.duration * 30))))
  track.values = (0...count).map { i in
    let time = clock.beginTime + clock.duration * Double(i) / Double(count)
    let functions = path.sample(clock.motionProgress(at: time))
    var list = MotionList()
    list.matrix = functions.reduce(CGAffineTransform.identity) { $1.affine.concatenating($0) }
    return NSValue(caTransform3D: pivot.applying(to: base, replacing: list))
  }
  for shadow in mirrors { shadow.add(track, forKey: key) }
  if old == target {
    track.delegate = running?.delegate
    transferMotion(track)
  } else {
    observe(track)
  }
  layer.add(track, forKey: key)
}
