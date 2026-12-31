import AppKit

/// Cumulative device-pixel edge snapping (1/64 pt layout units snapped half-up to backing scale)
/// so adjacent boxes never hairline-gap on Retina or 1x displays (`LLP 1252` D1/D4).
struct PixelGrid {
  let scale: CGFloat
  func snap(_ value: CGFloat) -> CGFloat {
    scale > 0 ? floor(value * scale + 0.5) / scale : value
  }
  func changesAlignment(from old: ExactSceneNode, to new: ExactSceneNode) -> Bool {
    let dx = CGFloat(new.x) - CGFloat(old.x)
    let dy = CGFloat(new.y) - CGFloat(old.y)
    return snap(dx) != dx || snap(dy) != dy
  }
  func snapRect(_ frame: CGRect, origin: CGPoint) -> CGRect {
    // Placement already includes the local offset in the absolute origin.
    let x0 = snap(origin.x)
    let y0 = snap(origin.y)
    return CGRect(
      x: x0 - snap(origin.x - frame.minX), y: y0 - snap(origin.y - frame.minY),
      width: max(0, snap(origin.x + frame.width) - x0),
      height: max(0, snap(origin.y + frame.height) - y0))
  }
}

@inline(__always) func macTemplateScale<T>(_: T, _: UInt32) -> CGFloat? { nil }
@inline(__always) func hasTemplates<T>(_: T) -> Bool { false }

typealias MacPlacement = (parent: NSView, frame: CGRect, origin: CGPoint, grid: PixelGrid)

extension SessionView {
  func containerView(_ v: NSView) -> NSView {
    macScrollDocumentContainer(v) ?? (v as? SceneBoxView)?.childContainer ?? v
  }

  func placement(_ id: UInt32, in snapshot: Snapshot) -> MacPlacement {
    let grid = PixelGrid(scale: textScale)
    func surface(_ pane: NSView) -> PixelGrid {
      guard let owner = pane.window, owner !== window else { return grid }
      return PixelGrid(scale: macRasterScale(pane, owner.backingScaleFactor))
    }
    guard let node = snapshot.node(id) else { return (self, .zero, .zero, grid) }
    var frame = node.frame
    let sheets = routeOwners.hasMounts
    if sheets, let pane = routeOwners.pane(id, node.generation) {
      frame.origin = routeOwners.localOrigin(id, node.generation, frame.origin)
      return (pane, frame, frame.origin, surface(pane))
    }
    var absOrigin = frame.origin
    var at = snapshot.parent(id)
    var parent: NSView?
    while let pid = UInt32(exactly: at), let pn = snapshot.node(pid) {
      if parent == nil {
        parent = views[pid].map { nativeSlot(self, id, $0, &frame) ?? containerView($0) }
        if parent == nil { frame = frame.offsetBy(dx: CGFloat(pn.x), dy: CGFloat(pn.y)) }
      }
      if let scale = macTemplateScale(snapshot, pid) {
        return (parent ?? self, frame, absOrigin, PixelGrid(scale: scale))
      }
      // New containers mount bottom-up. Their window may still be nil.
      if sheets, let pane = routeOwners.pane(pid, pn.generation) {
        let local = routeOwners.localOrigin(pid, pn.generation, pn.frame.origin)
        let origin = CGPoint(x: absOrigin.x + local.x, y: absOrigin.y + local.y)
        return (parent ?? pane, frame, origin, surface(pane))
      }
      if macosHasDialogs, isExternallyHostedAppDialog(self, pid), let content = views[pid] {
        return (parent ?? content, frame, absOrigin, surface(content))
      }
      absOrigin = CGPoint(x: absOrigin.x + CGFloat(pn.x), y: absOrigin.y + CGFloat(pn.y))
      at = snapshot.parent(pid)
    }
    return (parent ?? self, frame, absOrigin, grid)
  }

  func placeDialog(_ view: NSView, _ id: UInt32, _ snapshot: Snapshot, _ pane: NSView) {
    let (_, frame, origin, grid) = placement(id, in: snapshot)
    // AppKit fills a detent even when the dialog's intrinsic content is shorter.
    var bounds = frame
    bounds.size.height = max(bounds.height, pane.safeAreaRect.intersection(pane.bounds).height)
    _ = placeMacView(view, grid.snapRect(bounds, origin: origin, in: pane), id, snapshot)
  }

  func resnapDescendants(_ id: UInt32, in snapshot: Snapshot) {
    let ids = snapshot.subtree(snapshot.children(id))
    for child in ids { place(child, in: snapshot) }
    applyMacGroupedLines(self, snapshot, ids, EmptyCollection())
    applyMacSectionHeaders(self, snapshot, ids, changed: nil)
  }

  func place(_ id: UInt32, in snapshot: Snapshot) {
    guard let view = views[id], !isExternallyHostedAppDialog(self, id) else { return }
    let (target, frame, origin, grid) = placement(id, in: snapshot)
    let snapped = swiped(grid.snapRect(frame, origin: origin, in: target), id, snapshot)
    _ = placeMacView(view, snapped, id, snapshot)
  }

  @discardableResult
  func reorderSubviews(
    in snapshot: Snapshot, revision: Revision, onlyParents: [ObjectIdentifier: NSView]?
  ) -> Int {
    var byParent: [ObjectIdentifier: (NSView, [(UInt32, NSView)])] = [:]
    if let onlyParents {
      byParent = onlyParents.compactMapValues { parent in
        let ordered = orderedDirectChildren(of: parent, in: snapshot, revision: revision)
        return ordered.isEmpty ? nil : (parent, ordered)
      }
    } else {
      for id in snapshot.all {
        guard let view = views[id], let parent = view.superview else { continue }
        byParent[ObjectIdentifier(parent), default: (parent, [])].1.append((id, view))
      }
    }
    var reordered = 0
    // Reorder via `sortSubviews` so AppKit never resigns `firstResponder` during sibling reorder.
    // Keep backdrop views and a paragraph's reader behind scene children and sort siblings stably
    // by `(zPosition, order)`.
    for (_, (parent, rawDesired)) in byParent {
      var orderedNodes = rawDesired
      if rawDesired.count > 1 && rawDesired.contains(where: { ($0.1.layer?.zPosition ?? 0) != 0 }) {
        orderedNodes.sort { ($0.1.layer?.zPosition ?? 0) < ($1.1.layer?.zPosition ?? 0) }
      }
      let current = parent.subviews
      var fullDesired = current.filter {
        isAppBackdropSubview($0) || MacParagraph.isReader($0) || isMacSidebarBacking($0)
      }
      fullDesired.reserveCapacity(orderedNodes.count)
      for (nid, v) in orderedNodes {
        for carrier in appOuterShadowCarriers(self, nid) where carrier.superview === parent {
          fullDesired.append(carrier)
        }
        if let background = fieldMaterials[nid] { fullDesired.append(background) }
        if let glass = macGlassUnion(self, before: nid), glass.superview === parent {
          fullDesired.append(glass)
        }
        fullDesired.append(v)
      }
      if current.elementsEqual(fullDesired, by: ===) { continue }
      if deferAppScrollOrder(parent, fullDesired) { continue }
      reordered += 1
      Self.sortMacSubviews(parent, fullDesired)
    }
    return reordered
  }

  static func sortMacSubviews(_ parent: NSView, _ fullDesired: [NSView]) {
    var rank = [ObjectIdentifier: Int](minimumCapacity: fullDesired.count)
    for (i, v) in fullDesired.enumerated() { rank[ObjectIdentifier(v)] = i }
    withUnsafeMutablePointer(to: &rank) { ptr in
      parent.sortSubviews(
        { a, b, raw in
          let p = raw!.assumingMemoryBound(to: [ObjectIdentifier: Int].self)
          let ra = p.pointee[ObjectIdentifier(a)] ?? Int.max
          let rb = p.pointee[ObjectIdentifier(b)] ?? Int.max
          return ra < rb ? .orderedAscending : (ra > rb ? .orderedDescending : .orderedSame)
        }, context: ptr)
    }
  }

  func macTier(_ snapshot: Snapshot, _ node: ExactSceneNode) -> SceneTier {
    let tier = snapshot.tier(node)
    let isDrawn =
      tier != .nothing
      && (macDrawsBoxAlone(self, snapshot, node) || macDrawsImageAlone(self, snapshot, node))
    return isDrawn ? .nothing : tier
  }

  // The session owns the scene roots. Only layout-only nodes flatten into their parent.
  private func orderedDirectChildren(
    of parent: NSView, in snapshot: Snapshot, revision: Revision
  ) -> [(UInt32, NSView)] {
    var out: [(UInt32, NSView)] = []
    func collect(_ id: UInt32) {
      if let view = views[id] {
        if view.superview === parent { out.append((id, view)) }
      } else {
        snapshot.withChildren(id) { $0.forEach(collect) }
      }
    }
    if parent === self {
      for id in revision.children.prefix(Int(revision.header.roots)) { collect(id) }
    } else if let owner = (parent as? SceneBoxView)?.nodeId ?? macScrollDocumentNode(parent)
      ?? (parent as? MacBoxContent)?.owner?.nodeId
    {
      if let known = macChildViews(self, snapshot, owner, in: parent) { return known }
      snapshot.withChildren(owner) { $0.forEach(collect) }
    } else {
      for id in snapshot.all {
        if let view = views[id], view.superview === parent { out.append((id, view)) }
      }
    }
    return out
  }
}

/// The texts and images that have a view although the renderer draws them.
struct MacTextMounts {
  var all = false, nodes = Set<UInt32>()
  /// What was found of each paragraph of the scene that is shown.
  var alone: [UInt32: Bool] = [:]
  /// The texts without views that had a link when they were last looked at.
  var linked: Set<UInt32> = []
  /// Whether Tab was used, which goes through the links.
  var stops = false
}

@inline(__always) func nativeSlot<T>(_: T, _: UInt32, _: NSView, _: inout CGRect) -> NSView? { nil }
@inline(__always) private func macGlassUnion<T>(_: T, before _: UInt32) -> NSView? { nil }
