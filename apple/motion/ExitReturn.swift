import UIKit

@inline(__always)
private func drawDisplayedExit<T: UIView>(
  _: T, over _: CALayer?, from _: CALayer?, bounds _: CGRect, in _: CGContext,
  motion _: MotionHost, session _: SessionView
) -> Bool { false }

@inline(__always) private func exitMotionResult(_: some UIView, _: UInt32) -> (Bool) -> Void {
  { _ in }
}

extension MotionHost {
  var activeGhostCount: Int { exits.active.count }

  func captureExit(
    _ id: UInt32, on session: SessionView, parent: Int64, wire: String, specs: [MotionAnimSpec]
  ) {
    let view = session.views[id]
    let paintLayer = paintLayerFor(id, on: session)
    if let view {
      guard view.window != nil else { return }
    } else {
      guard session.window != nil else { return }
    }
    if let snapshot = session.snapshot {
      var ancestor = parent
      while ancestor >= 0 {
        let aid = UInt32(ancestor)
        if snapshot.node(aid) == nil { return }
        ancestor = snapshot.parent(aid)
      }
      if let superview = view?.superview, superview !== session, superview.tag > 0 {
        let svId = UInt32(bitPattern: Int32(truncatingIfNeeded: superview.tag))
        if snapshot.node(svId) == nil { return }
      }
    }
    guard let parentLayer = view?.layer.superlayer ?? paintLayer?.superlayer else { return }
    let sourceLayer = view?.layer ?? paintLayer!
    let styleLayer = paintLayer ?? sourceLayer
    let backing = independentLayer(paintLayer, beside: view)

    guard
      specs.contains(where: { spec in
        guard !spec.paused, !spec.infinite || spec.durationMs == 0 else { return false }
        return Double(spec.delayMs) + Double(spec.durationMs) * Double(spec.iterations) > 0
      })
    else { return }

    let bounds = sourceLayer.bounds
    let presented = session.exitPresentation(sourceLayer)
    let liveTransform = presented?.transform ?? sourceLayer.transform
    let liveOpacity = presented?.opacity ?? sourceLayer.opacity
    let exitHasBg = specs.contains { spec in
      spec.stops.contains { $0.background != nil }
    }

    let address = MotionWire.decode(wire)?.exitAddress
    let carrier = view.flatMap { source -> UIView? in
      guard address != nil, source.superview != nil,
        source is UILabel || type(of: source) == PlatformBox.self
      else { return nil }
      let copy = type(of: source).init()
      copy.isUserInteractionEnabled = false
      copy.accessibilityElementsHidden = true
      copy.isAccessibilityElement = false
      copy.isOpaque = false
      return copy
    }
    // A paint layer comes back as the class that `style` asks for.
    let ghost = carrier?.layer ?? (view == nil ? type(of: sourceLayer).init() : CALayer())
    let picture = carrier.map { _ in CALayer() }
    suppressLayerActions(ghost)
    ghost.bounds = bounds
    ghost.position = sourceLayer.position
    ghost.anchorPoint = sourceLayer.anchorPoint
    ghost.zPosition = sourceLayer.zPosition
    ghost.transform = liveTransform
    ghost.opacity = liveOpacity
    ghost.cornerRadius = styleLayer.cornerRadius
    ghost.cornerCurve = styleLayer.cornerCurve
    ghost.maskedCorners = styleLayer.maskedCorners
    ghost.masksToBounds = styleLayer.masksToBounds || styleLayer.cornerRadius > 0

    let renderScale = Self.exitScale(
      bounds.size, in: (view?.window ?? session.window)?.bounds.size ?? .zero,
      displayScale: displayScale(for: view, on: session))
    ghost.contentsScale = max(renderScale, 0.001)
    let savedBg = styleLayer.backgroundColor

    if bounds.width > 0 && bounds.height > 0 && bounds.width * renderScale >= 1
      && bounds.height * renderScale >= 1
    {
      let savedViewOp = view?.layer.opacity
      let savedPaintOp = paintLayer?.opacity
      withoutMotionActions {
        view?.layer.opacity = 1
        paintLayer?.opacity = 1
        if exitHasBg { styleLayer.backgroundColor = nil }
      }

      let format = UIGraphicsImageRendererFormat()
      format.scale = renderScale
      format.opaque = false
      let image = UIGraphicsImageRenderer(size: bounds.size, format: format).image { ctx in
        if let view, liveOpacity == 1, savedViewOp == 1, !exitHasBg,
          drawDisplayedExit(
            view, over: backing, from: presented, bounds: bounds, in: ctx.cgContext,
            motion: self, session: session)
        {
          return
        }
        backing?.render(in: ctx.cgContext)
        view?.layer.render(in: ctx.cgContext)
      }
      if let picture {
        picture.contentsScale = ghost.contentsScale
        picture.frame = bounds
        picture.contents = image.cgImage
        ghost.addSublayer(picture)
      } else {
        ghost.contents = image.cgImage
      }

      withoutMotionActions {
        if let savedViewOp { view?.layer.opacity = savedViewOp }
        if let savedPaintOp { paintLayer?.opacity = savedPaintOp }
        if exitHasBg { styleLayer.backgroundColor = savedBg }
      }
    }
    if exitHasBg {
      ghost.backgroundColor = savedBg
    }
    if let carrier, let view {
      view.superview?.insertSubview(carrier, aboveSubview: view)
    } else {
      parentLayer.insertSublayer(ghost, above: sourceLayer)
    }

    let predecessor = parentLayer.sublayers?.prefix(while: { $0 !== sourceLayer })
      .last(where: { $0 !== paintLayer })
    let isDark = isDarkScheme(for: view, on: session)
    let restAlpha = CGFloat(liveOpacity)
    var exitRestTransform = restingTransform(for: id, size: bounds.size, on: session)
    exitRestTransform.offset = CGPoint(x: liveTransform.m41, y: liveTransform.m42)
    exitRestTransform.depth = liveTransform.m43
    exitRestTransform.adoptShown(liveTransform)
    // Core Animation splits a mirrored matrix into a half turn in space and negative factors.
    // Scale tracks replace only the factors, so give them a ghost that is not mirrored.
    let shown = exitRestTransform.scale
    if shown.x * shown.y < 0,
      specs.contains(where: { $0.stops.contains { $0.scale != nil } })
    {
      let factors = CGPoint(x: abs(shown.x), y: abs(shown.y))
      ghost.transform = makeTransform(
        for: MotionPose(scale: factors), restTransform: exitRestTransform)
    }
    let basis = KeyframeBasis(
      size: bounds.size, alpha: restAlpha, transform: exitRestTransform,
      background: restingBackgroundPair(for: id, on: session))

    let departure = Departure(
      layer: ghost, carrier: carrier, picture: picture, predecessor: predecessor,
      key: address.map { ExitKey($0, parent, session.snapshot) }
        ?? .anonymous(ObjectIdentifier(ghost)),
      started: session.exitTime, specs: specs, basis: basis,
      returning: exits.returns[id] ?? [], finish: exitMotionResult(session, id))
    CATransaction.begin()
    exits.record(departure)
    var initialExitPose = MotionPose()
    for (idx, spec) in specs.enumerated()
    where !spec.paused && !(spec.infinite && spec.durationMs > 0) {
      let delegate = makeExitDelayDelegate(
        spec, index: idx, ghost: ghost, basis: basis, restingTransform: liveTransform,
        restingBg: savedBg, isDark: isDark)
      let outcome = attachSingleKeyframeSpec(
        spec, index: idx, initialLocalTime: 0, nodeId: id, runToken: 0, layers: [ghost],
        bgLayer: ghost, basis: basis, restingBg: savedBg, isDark: isDark, isExit: true,
        exitDelayDelegate: delegate)
      let progress: Double
      let before: Bool
      switch outcome {
      case .delayedZeroActive where spec.fillsBefore:
        before = spec.initialProgress == 0
        progress = spec.initialProgress
      case .completedImmediately where spec.fillsAfter:
        Self.pruneGhostKeys(ghost, before: idx, keyPaths: Self.animatedKeyPaths(of: spec))
        before = spec.finalBefore
        progress = Self.finalDirectedProgress(spec)
      default:
        continue
      }
      initialExitPose.merge(sampleSpec(spec, atProgress: progress, before: before, basis: basis))
    }
    if !initialExitPose.isEmpty {
      if let op = initialExitPose.opacity {
        ghost.opacity = Float(min(max(CGFloat(op), 0), 1))
      }
      if initialExitPose.hasTransform {
        ghost.transform = makeTransform(for: initialExitPose, restTransform: exitRestTransform)
      }
      if let bg = initialExitPose.background {
        ghost.backgroundColor = packedCGColor(isDark ? bg.1 : bg.0)
      }
    }
    CATransaction.commit()
  }
}

private enum ExitKey: Hashable {
  case occurrence([UInt8], Int64, UInt32?)
  case anonymous(ObjectIdentifier)

  init(_ address: [UInt8], _ parent: Int64, _ snapshot: Snapshot?) {
    self = .occurrence(
      address, parent, UInt32(exactly: parent).flatMap { snapshot?.node($0)?.generation })
  }
}

private struct ReturnTime {
  let channels: UInt8
  let end: Double
}

private struct Departure {
  let layer: CALayer
  let carrier: UIView?
  let picture: CALayer?
  weak var predecessor: CALayer?
  let key: ExitKey
  let started: Double
  let specs: [MotionAnimSpec]
  let basis: KeyframeBasis
  let returning: [ReturnTime]
  let finish: (Bool) -> Void
  var displayed: (opacity: Float, transform: CATransform3D, background: CGColor?)?

  @MainActor func interrupt(on session: SessionView) -> Departure {
    var copy = self
    if let shown = session.exitPresentation(layer) {
      copy.displayed = (shown.opacity, shown.transform, shown.backgroundColor)
    }
    remove(finished: false)
    return copy
  }

  @MainActor func remove(finished: Bool) {
    layer.removeAllAnimations()
    if let carrier {
      carrier.removeFromSuperview()
    } else {
      layer.removeFromSuperlayer()
    }
    finish(finished)
  }

  // UIKit may reinsert a surviving view above the snapshot during the same apply.
  // Repair only that inversion so newly presented overlays stay in front.
  func restoreOrder() {
    guard let parent = layer.superlayer, let predecessor, predecessor.superlayer === parent,
      predecessor.zPosition == layer.zPosition, let children = parent.sublayers,
      let index = children.firstIndex(of: layer), children[index...].contains(predecessor)
    else { return }
    parent.insertSublayer(layer, above: predecessor)
  }
}

@MainActor final class ExitLayers {
  fileprivate var active: [ExitKey: Departure] = [:]
  private var mounted: [UInt32: Departure] = [:]
  fileprivate var returns: [UInt32: [ReturnTime]] = [:]

  func forget(_ id: UInt32) { returns[id] = nil }

  fileprivate func record(_ exit: Departure) {
    let key = exit.key
    active.updateValue(exit, forKey: key)?.remove(finished: false)
    CATransaction.setCompletionBlock { [weak self, weak layer = exit.layer] in
      finishMotionOnMain {
        guard let self, let layer, self.active[key]?.layer === layer else { return }
        self.active.removeValue(forKey: key)?.remove(finished: true)
      }
    }
  }

  func restoreOrder() {
    for exit in active.values { exit.restoreOrder() }
  }

  func clear() {
    for exit in active.values { exit.remove(finished: false) }
    active.removeAll()
    returns.removeAll()
    endMount()
  }

  func endMount() { mounted.removeAll(keepingCapacity: true) }

  func prune(attachedTo view: CALayer?, paintLayer: CALayer?) {
    for (key, exit) in active {
      guard let owner = exit.layer.superlayer, owner === view || owner === paintLayer else {
        continue
      }
      active.removeValue(forKey: key)?.remove(finished: false)
    }
  }

  // A fresh view carries the exit picture. Claim it before consulting the general
  // pool so that the new mount can draw on the layer that was already moving.
  fileprivate func claim(_ session: SessionView, _ id: UInt32, _ type: UIView.Type?) -> CALayer? {
    guard !active.isEmpty, let snapshot = session.snapshot,
      let _: ExactSceneKeyframeAnim = snapshot.row(id, .keyframeanim)
    else { return nil }
    let wire = stringBytes {
      exact_snapshot_side_text(snapshot.raw, SceneTable.keyframeanim.rawValue, UInt64(id), $0)
    }
    guard let address = MotionWire.decode(wire)?.exitAddress,
      let exit = active[ExitKey(address, snapshot.parent(id), snapshot)],
      exit.layer.superlayer != nil,
      exit.carrier.map({ ObjectIdentifier(Swift.type(of: $0)) }) == type.map(ObjectIdentifier.init)
    else { return nil }
    active.removeValue(forKey: exit.key)
    mounted[id] = exit.interrupt(on: session)
    let layer = exit.layer
    withoutMotionActions {
      exit.picture?.removeFromSuperlayer()
      layer.contents = nil
      layer.actions = nil
      layer.transform = CATransform3DIdentity
      layer.opacity = 1
      layer.backgroundColor = nil
      layer.cornerRadius = 0
      layer.masksToBounds = false
      layer.zPosition = 0
      layer.anchorPoint = CGPoint(x: 0.5, y: 0.5)
      layer.cornerCurve = .circular
      layer.maskedCorners = [
        .layerMinXMinYCorner, .layerMinXMaxYCorner, .layerMaxXMinYCorner, .layerMaxXMaxYCorner,
      ]
      if let view = exit.carrier {
        view.accessibilityElementsHidden = false
        view.isAccessibilityElement = view is UILabel
        view.isUserInteractionEnabled = !(view is UILabel)
        layer.contentsScale = session.traitCollection.displayScale
      }
    }
    return layer
  }

  func enter(
    _ specs: [MotionAnimSpec], address: [UInt8]?, id: UInt32, session: SessionView,
    host: MotionHost, mounting: Bool
  ) -> [MotionAnimSpec] {
    forget(id)
    guard let address, let snapshot = session.snapshot else { return specs }
    let exit: Departure
    if let claimed = mounted.removeValue(forKey: id) {
      exit = claimed
    } else {
      guard let other = active[ExitKey(address, snapshot.parent(id), snapshot)],
        let layer = session.views[id]?.layer ?? host.paintLayerFor(id, on: session),
        layer.superlayer != nil, layer.superlayer === other.layer.superlayer
      else { return specs }
      active.removeValue(forKey: other.key)
      exit = other.interrupt(on: session)
    }
    guard mounting, !host.isReduceMotionEnabled else { return specs }
    let now = session.exitTime
    let (entrance, tracks) = exit.resuming(specs, at: now - exit.started, host: host)
    for track in tracks {
      returns[id, default: []].append(
        ReturnTime(
          channels: MotionHost.channelMask(of: track), end: now + Double(track.durationMs) / 1000))
    }
    return entrance + tracks
  }
}

@MainActor func returningView(_ session: SessionView, _ id: UInt32, _ type: UIView.Type) -> UIView?
{
  MotionHost.attached(to: session)?.exits.claim(session, id, type)?.delegate as? UIView
}

@MainActor func returningLayer(_ session: SessionView, _ id: UInt32) -> CALayer? {
  MotionHost.attached(to: session)?.exits.claim(session, id, nil)
}

extension Departure {
  private func packedBackground(_ color: CGColor) -> UInt32? {
    var r: CGFloat = 0
    var g: CGFloat = 0
    var b: CGFloat = 0
    var a: CGFloat = 0
    guard UIColor(cgColor: color).getRed(&r, green: &g, blue: &b, alpha: &a) else { return nil }
    return [r, g, b, a].reduce(0) { ($0 << 8) | UInt32((min(1, max(0, $1)) * 255).rounded()) }
  }

  // The last exit to write a channel owns its return. Put a sampled first stop on a
  // forward entrance, or let the existing player supply the new resting value at 100%.
  // The entrance comes first, followed by the tracks that return on their own.
  @MainActor func resuming(
    _ entries: [MotionAnimSpec], at elapsed: Double, host: MotionHost
  ) -> ([MotionAnimSpec], [MotionAnimSpec]) {
    var entrance = entries
    var result: [MotionAnimSpec] = []
    var taken: UInt8 = 0
    for spec in specs.reversed() where !spec.paused && !spec.infinite {
      let delay = Double(spec.delayMs) / 1000
      let local = min(elapsed, delay + spec.activeDuration)
      let mask = MotionHost.channelMask(of: spec) & ~taken
      guard mask != 0 else { continue }
      let progress =
        MotionHost.directedProgress(spec, atLocalTime: local)
        ?? (local >= delay ? MotionHost.finalDirectedProgress(spec) : nil)
      guard let progress else { continue }
      taken |= mask
      var pose = host.sampleSpec(
        spec, atProgress: progress, before: spec.beforeFlag(at: local), basis: basis)
      if let displayed {
        pose.opacity = displayed.opacity
        if pose.background != nil, let color = displayed.background,
          let rgba = packedBackground(color)
        {
          pose.background = (rgba, rgba)
        }
        let matrix = displayed.transform
        var shown = basis.transform
        let flat = shown.adoptShown(matrix)
        pose.translate = (CGPoint(x: matrix.m41, y: matrix.m42), matrix.m43)
        if flat {
          pose.scale = shown.scale
          if let angle = pose.rotateDeg, shown.scale != .zero {
            pose.rotateDeg = angle + (shown.zDegrees - angle).remainder(dividingBy: 360)
          }
        }
      }
      func track(_ mask: UInt8, _ duration: Double, _ easing: MotionEasingSpec) -> MotionAnimSpec {
        var track = MotionAnimSpec(
          name: "", durationMs: Float(duration), delayMs: 0, iterations: 1, infinite: false,
          paused: false, direction: 0, fillMode: 0, easing: easing, transforms: [],
          transformStops: 0, stops: [])
        track.start(at: pose, channels: mask)
        return track
      }
      var channels = mask
      // The last entrance that shows at the turn owns a property, as in CSS. When all of them
      // wait without a fill, the first to start does.
      let order = entries.indices.sorted {
        (entries[$0].turnDelay, $1) < (entries[$1].turnDelay, $0)
      }
      for i in order {
        let entry = entries[i]
        let shared = channels & MotionHost.channelMask(of: entry)
        guard shared != 0 else { continue }
        channels &= ~shared
        if entry.direction == 0 && entry.iterations == 1 && !entry.infinite && !entry.paused
          && entry.transforms.isEmpty
        {
          entrance[i].start(at: pose, channels: shared)
          // Properties of the entrance alone keep its fill mode, so hold only the shared ones.
          let wait = Double(entry.turnDelay)
          if wait > 0 { entrance.append(track(shared, wait, .steps(1, 1))) }
        }
      }
      // A delay counts for the properties that the exit held at a first frame of their own.
      var opening = spec
      opening.stops = Array(spec.stops.prefix { $0.offset == 0 })
      let declared = MotionHost.channelMask(of: opening)
      func resume(_ mask: UInt8, remaining: Double) {
        for own in [true, false] {
          let part = own ? mask & declared : mask & ~declared
          let played = elapsed - (own && spec.fillsBefore ? min(0, delay) : delay)
          let duration = min(Double(spec.durationMs), (remaining + max(0, played)) * 1000)
          guard part != 0, duration > 0 else { continue }
          let easing = own ? opening.stops.first?.easing ?? spec.easing : spec.easing
          result.append(track(part, duration, easing))
        }
      }
      // A new exit can combine properties that were returning at different speeds.
      for previous in returning where previous.end > started {
        resume(channels & previous.channels, remaining: previous.end - started)
        channels &= ~previous.channels
      }
      resume(channels, remaining: 0)
    }
    return (entrance, result)
  }
}

extension MotionAnimSpec {
  // The time without an effect after the turn.
  fileprivate var turnDelay: Float { fillsBefore ? 0 : max(0, delayMs) }

  fileprivate mutating func start(at pose: MotionPose, channels: UInt8) {
    // The last declaration of each property at 0% supplies its easing. Keep
    // other properties intact and supply any missing start values at the first stop.
    let count = stops.prefix { $0.offset == 0 }.count
    var pending = channels
    for i in (0..<max(1, count)).reversed() {
      let old = count == 0 ? nil : stops[i]
      func start<T>(_ channel: UInt8, _ original: T?, _ shown: T?) -> T? {
        guard channels & channel != 0 else { return original }
        guard pending & channel != 0, i == 0 || original != nil else { return nil }
        pending &= ~channel
        return shown
      }
      let move = pose.translate.map { (Float($0.0.x), Float($0.0.y), Float(0), Float(0)) }
      let scale = pose.scale.map { SIMD2(Float($0.x), Float($0.y)) }
      let stop = MotionStopSpec(
        offset: 0, easing: old?.easing,
        opacity: start(MotionWire.propOpacity, old?.opacity, pose.opacity),
        translate: start(MotionWire.propTranslate, old?.translate, move),
        scale: start(MotionWire.propScale, old?.scale, scale),
        rotate: start(MotionWire.propRotate, old?.rotate, pose.rotateDeg.map(Float.init)),
        background: start(MotionWire.propBackground, old?.background, pose.background))
      if count == 0 { stops.insert(stop, at: 0) } else { stops[i] = stop }
    }
  }
}
