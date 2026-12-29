import CoreGraphics
import ObjectiveC
import QuartzCore
import UIKit

@MainActor func rasterRow(_ host: SessionView, _ id: UInt32) -> (boundary: Bool, view: UIView?) {
  RowRasterHost.attached(to: host)?.presentation(id) ?? (false, nil)
}

// Native mounting resolves the actual container after view swaps and wrapper changes.
@MainActor func noteRasterContainer(_ view: SessionView, _ id: UInt32) {
  if view.views[id] is UIScrollView { RowRasterHost.attached(to: view)?.dirtyPanes.insert(id) }
}

private final class RowRasterAssocKey {
  static let token = RowRasterAssocKey()
}

/// Session-owned off-main list-row raster coordinator (`P12`, `LLP 1238.000`, `LLP 1250.002`).
/// Attached to `SessionView` via associated object so non-list apps carry 0 stored properties (`P9`).
final class RowRasterHost {
  typealias DecodedImages = [UInt32: (
    generation: UInt32, cgImage: CGImage, mode: RowRasterImageContentMode, radius: CGFloat
  )]

  struct ActiveTile {
    let key: RowRasterKey
    let nodeGeneration: UInt32
    let view: RasterRowHostView
    let subtree: [UInt32]
    let decodedImages: DecodedImages
  }

  private struct PendingRow {
    let scrollId: UInt32
    let frame: CGRect
    let captured: CapturedRow
  }

  private weak var owner: SessionView?
  let shelf: RowRasterShelf
  private let renderCache = RowRasterRenderCache()
  private let queue: DispatchQueue
  var activeTiles: [UInt32: ActiveTile] = [:]
  private var accessElements: [UInt32: (generation: UInt32, element: UIAccessibilityElement)] = [:]
  private var pendingOffscreenRows: [UInt32: PendingRow] = [:]
  var deferredAssetRepaints: [UInt32: (scrollId: UInt32, nodeGeneration: UInt32)] = [:]
  private var inFlightTokens: [UInt32: RasterCancelToken] = [:]
  var warmingAssets: [UInt32: [(NSString, UUID)]] = [:]
  var warmDecodedImages: [UInt32: DecodedImages] = [:]
  var reportedNaturalSizes: [UInt32: UInt32] = [:]
  private var activeScrollers: Set<UInt32> = []
  private var lastScrollSample: [UInt32: (y: CGFloat, t: CFTimeInterval, vel: CGFloat)] = [:]
  private var viewPool: [RasterRowHostView] = []
  private var scrollerViewPool: [UInt32: [RasterRowHostView]] = [:]
  fileprivate var dirtyPanes = Set<UInt32>()
  private var batching = false
  private var lastTraitSignature: Int = 0
  private var memoryObserver: NSObjectProtocol?

  /// Bitmask of scene side tables admitted by `RowRasterPainter` (`LLP 1250.002` D1/D3),
  /// derived from the active generated `SceneTable` enum (`P15`).
  private static let allowedTableMask: UInt64 =
    (1 << SceneTable.node.rawValue) | (1 << SceneTable.text.rawValue)
    | (1 << SceneTable.label.rawValue) | (1 << SceneTable.authored.rawValue)
    | (1 << SceneTable.font.rawValue) | (1 << SceneTable.site.rawValue)
    | (1 << SceneTable.paint.rawValue) | (1 << SceneTable.textcolour.rawValue)
    | (1 << SceneTable.textstyle.rawValue) | rowRasterHeadingTableMask(Snapshot.self)
  private static let imageTableMask: UInt64 = rowRasterImageTableMask()
  private static let slopBit: UInt64 = 1 << SceneTable.slop.rawValue
  private static let clipRectBit: UInt64 = 1 << SceneTable.cliprect.rawValue
  private static let paintOrderBit: UInt64 = 1 << SceneTable.paintorder.rawValue
  private static let paintBit: UInt64 = 1 << SceneTable.paint.rawValue
  private static let textColourBit: UInt64 = 1 << SceneTable.textcolour.rawValue
  private static let textStyleBit: UInt64 = 1 << SceneTable.textstyle.rawValue

  private static let disqualifiedFlags: UInt32 =
    SceneFlag.editable | SceneFlag.focusable | SceneFlag.scrolls
    | SceneFlag.nativeHover | SceneFlag.nativeContextMenu | SceneFlag.authoredInert

  private init(owner: SessionView) {
    self.owner = owner
    let screen = owner.window?.windowScene?.screen ?? UIScreen.main
    let screenWidth = screen.bounds.width
    let screenHeight = screen.bounds.height
    let screenScale = max(1, screen.scale)
    // Size the tile shelf for ~4.5× the device's full-screen pixel area so a 3×-viewport
    // mounted window of 2× tiles + in-flight lookahead never hits `.refusedPinnedBudget`
    // (on a 12.9" iPad Pro @2x, 3× viewport is ~67 MiB -> 96 MiB budget; phones stay 32 MiB).
    let screenBytes = Int(ceil(screenWidth * screenScale) * ceil(screenHeight * screenScale)) * 4
    let budget = max(32 * 1024 * 1024, min(96 * 1024 * 1024, (screenBytes * 9) / 2))
    self.shelf = RowRasterShelf(sessionId: owner.identity, maxBytes: budget)
    coordinateImageDecodedBudget(
      owner, limitBytes: screenWidth >= 700 ? 64 * 1024 * 1024 : 28 * 1024 * 1024)
    self.queue = DispatchQueue(
      label: "exact.row-raster.\(owner.identity)",
      qos: .userInteractive,
      attributes: .concurrent
    )
    self.memoryObserver = NotificationCenter.default.addObserver(
      forName: UIApplication.didReceiveMemoryWarningNotification,
      object: nil,
      queue: .main
    ) { [weak self] _ in
      guard let self else { return }
      self.shelf.handleMemoryWarning()
      self.renderCache.clear()
      if let owner = self.owner { trimImageDecodedCache(owner, to: 0) }
    }
  }

  deinit {
    if let memoryObserver { NotificationCenter.default.removeObserver(memoryObserver) }
    shelf.teardown()
  }

  private static func assocKey() -> UnsafeRawPointer {
    UnsafeRawPointer(Unmanaged.passUnretained(RowRasterAssocKey.token).toOpaque())
  }

  static func attached(to view: SessionView) -> RowRasterHost? {
    objc_getAssociatedObject(view, assocKey()) as? RowRasterHost
  }

  static func ensure(on view: SessionView) -> RowRasterHost {
    if let existing = attached(to: view) { return existing }
    let host = RowRasterHost(owner: view)
    objc_setAssociatedObject(view, assocKey(), host, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return host
  }

  static func detach(from view: SessionView) {
    guard let host = attached(to: view) else { return }
    host.teardown()
    objc_setAssociatedObject(view, assocKey(), nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  static func setScrollerActive(_ view: SessionView, scrollId: UInt32, active: Bool) {
    guard let host = attached(to: view) else { return }
    if active {
      host.activeScrollers.insert(scrollId)
    } else {
      host.activeScrollers.remove(scrollId)
    }
    let anyActive = !host.activeScrollers.isEmpty
    host.shelf.isScrolling = anyActive
    if !anyActive {
      host.shelf.trimRestingTo(targetBytes: host.shelf.maxBytes / 4)
      host.upgradeDraftTilesIfNeeded(view: view)
      if !host.deferredAssetRepaints.isEmpty,
        let scroll = view.views[scrollId] as? UIScrollView
      {
        host.flushDeferredAssetRepaints(view: view, scroll: scroll)
      }
    }
  }

  /// Fail-closed visibility proximity guard (`LLP 1250.002` D2): tracks instantaneous scroll
  /// velocity and synchronously materializes approaching off-screen rows before they enter the
  /// visible rect (zero blank frames guaranteed).
  static func materializeApproachingRows(_ view: SessionView, scroll: UIScrollView) {
    guard let host = attached(to: view) else { return }
    let sid = UInt32(clamping: scroll.tag)
    let y = scroll.contentOffset.y
    let now = CACurrentMediaTime()
    var velocity: CGFloat = 0
    if let prev = host.lastScrollSample[sid] {
      let dt = now - prev.t
      let dy = abs(y - prev.y)
      if dt > 0.0005, dt < 0.25, dy < max(400, scroll.bounds.height * 2.5) {
        velocity = prev.vel * 0.5 + dy / CGFloat(dt) * 0.5
      }
    }
    host.lastScrollSample[sid] = (y, now, velocity)
    // Keep shelf aware of programmatic scrolling too (`isDragging`/`isDecelerating` are false
    // for CADisplayLink drivers, so mark scrolling true while velocity > 0).
    if velocity > 100 && !host.shelf.isScrolling {
      host.shelf.isScrolling = true
    }
    if !host.deferredAssetRepaints.isEmpty {
      host.flushDeferredAssetRepaints(view: view, scroll: scroll)
    }
    if !host.warmingAssets.isEmpty {
      host.rebalanceWarmAssetPriorities(view: view, scroll: scroll)
    }
    guard !host.pendingOffscreenRows.isEmpty else { return }
    host.materializeApproaching(view: view, scroll: scroll)
  }

  func currentScrollVelocity(_ scrollId: UInt32) -> CGFloat {
    guard let sample = lastScrollSample[scrollId], CACurrentMediaTime() - sample.t < 0.15 else {
      return 0
    }
    return sample.vel
  }

  private func isExtremeScrollVelocity(_ scrollId: UInt32) -> Bool {
    currentScrollVelocity(scrollId) >= 20_000
  }

  private func renderSnapshot(_ snap: RowRasterSnapshot, fast: Bool) -> RowRasterSnapshot {
    guard fast, snap.scale > 1 else { return snap }
    return RowRasterSnapshot(
      key: draftKey(for: snap), sizePt: snap.sizePt, scale: 1, isOpaque: snap.isOpaque,
      items: snap.items)
  }

  private func draftKey(for snap: RowRasterSnapshot) -> RowRasterKey {
    RowRasterKey(
      contentDigest: snap.key.contentDigest,
      envEpoch: snap.key.envEpoch,
      widthPx: Self.clampedPixelDimension(snap.sizePt.width),
      heightPx: Self.clampedPixelDimension(snap.sizePt.height)
    )
  }

  private static func clampedPixelDimension(_ value: CGFloat) -> Int32 {
    guard value.isFinite, value > 0 else { return 0 }
    let rounded = ceil(value)
    guard rounded <= CGFloat(Int32.max) else { return 0 }
    return Int32(rounded)
  }

  private func upgradeDraftTilesIfNeeded(view: SessionView) {
    guard let scene = view.snapshot else { return }
    let targetScale = currentScale(view)
    guard targetScale > 1.0 else { return }
    for (rowId, tile) in activeTiles where tile.view.layer.contentsScale < targetScale {
      guard let rowNode = scene.node(rowId),
        let captured = captureRowIfEligible(
          rowId: rowId, rowNode: rowNode, view: view, snapshot: scene, scale: targetScale)
      else { continue }
      if let cached = shelf.cachedImage(for: captured.snapshot.key) {
        installTile(captured, cached, view, scene)
      } else {
        enqueueRaster(captured)
      }
    }
  }

  static func refreshTraits(_ view: SessionView) {
    guard let host = attached(to: view), host.syncTraitEnvironment(view) else { return }
    host.renderCache.clear()
    host.deferredAssetRepaints.removeAll()
    for token in host.inFlightTokens.values { token.cancel() }
    host.inFlightTokens.removeAll()
    guard let scene = view.snapshot else { return }
    let scale = host.currentScale(view)
    for rowId in Array(host.activeTiles.keys) {
      guard let rowNode = scene.node(rowId),
        let captured = host.captureRowIfEligible(
          rowId: rowId, rowNode: rowNode, view: view, snapshot: scene, scale: scale),
        let image = RowRasterPainter.render(captured.snapshot, cache: host.renderCache)
      else {
        host.restoreNative(rowId, view, scene)
        continue
      }
      host.shelf.storeRendered(key: captured.snapshot.key, image: image)
      host.installTile(captured, image, view, scene, warmAssets: false)
    }
    host.exposeRows(view)
  }

  static func prepareApply(
    _ view: SessionView,
    snapshot: Snapshot,
    touched: inout Set<UInt32>,
    gates: inout Set<UInt32>,
    geometry: inout [UInt32],
    replaced: inout [UInt32],
    reordered: inout [UInt32],
    moved: inout [UInt32],
    removed: [UInt32]
  ) {
    let host = ensure(on: view)
    host.batching = true
    let (skipped, restored) = host.prepareApply(
      view: view, snapshot: snapshot, touched: touched, moved: moved, removed: removed)
    host.batching = false
    for ids in [reordered, replaced, moved, restored] where !ids.isEmpty {
      for id in ids {
        if let pane = host.scrollOwner(id, snapshot) { host.dirtyPanes.insert(pane) }
      }
    }
    // A moved child can leave one capture and enter another in the same revision.
    if !restored.isEmpty {
      touched.formUnion(restored)
      gates.formUnion(restored)
      geometry.append(contentsOf: restored)
      replaced.append(contentsOf: restored)
    }
    if !skipped.isEmpty {
      touched.subtract(skipped)
      gates.subtract(skipped)
      geometry.removeAll { skipped.contains($0) }
      replaced.removeAll { skipped.contains($0) }
      reordered.removeAll { skipped.contains($0) }
      moved.removeAll { skipped.contains($0) }
    }
  }

  static func finishApply(_ view: SessionView, snapshot: Snapshot) {
    guard let host = attached(to: view) else { return }
    host.exposeRows(view)
    host.repositionActiveTiles(view: view, snapshot: snapshot)
  }

  // A resize can expose a deferred row without a scroll event.
  private func exposeRows(_ view: SessionView) {
    var exposed = Set<UInt32>()
    for pending in pendingOffscreenRows.values {
      let id = pending.scrollId
      guard !exposed.contains(id), let scroll = view.views[id] as? UIScrollView,
        scroll.bounds.intersects(pending.frame)
      else { continue }
      exposed.insert(id)
    }
    for id in exposed {
      if let scroll = view.views[id] as? UIScrollView {
        materializeApproaching(view: view, scroll: scroll)
      }
    }
  }

  // UIKit can query an element after releasing the array that exposed it.
  @MainActor func accessElement(_ node: ExactSceneNode, _ parent: UIView) -> UIAccessibilityElement
  {
    if let held = accessElements[node.node], held.generation == node.generation {
      held.element.accessibilityContainer = parent
      return held.element
    }
    let element = UIAccessibilityElement(accessibilityContainer: parent)
    accessElements[node.node] = (node.generation, element)
    return element
  }

  fileprivate func presentation(_ id: UInt32) -> (boundary: Bool, view: UIView?) {
    let tile = activeTiles[id]?.view
    return (tile != nil || pendingOffscreenRows[id] != nil, tile)
  }

  private func teardown() {
    if let memoryObserver {
      NotificationCenter.default.removeObserver(memoryObserver)
      self.memoryObserver = nil
    }
    for (_, tile) in activeTiles {
      tile.view.clearForReuse()
      tile.view.removeFromSuperview()
    }
    activeTiles.removeAll()
    pendingOffscreenRows.removeAll()
    deferredAssetRepaints.removeAll()
    warmDecodedImages.removeAll()
    reportedNaturalSizes.removeAll()
    for token in inFlightTokens.values { token.cancel() }
    inFlightTokens.removeAll()
    if let owner {
      for rowId in Array(warmingAssets.keys) { cancelWarmAssets(rowId, view: owner) }
    }
    warmingAssets.removeAll()
    activeScrollers.removeAll()
    lastScrollSample.removeAll()
    for views in scrollerViewPool.values {
      for v in views {
        v.clearForReuse()
        v.removeFromSuperview()
      }
    }
    scrollerViewPool.removeAll()
    viewPool.removeAll()
    renderCache.clear()
    shelf.teardown()
  }

  private func syncTraitEnvironment(_ view: SessionView) -> Bool {
    let traits = view.traitCollection
    let style = traits.userInterfaceStyle.rawValue
    let content = traits.preferredContentSizeCategory.rawValue
    let scale = Int((currentScale(view) * 100).rounded())
    var h = Hasher()
    h.combine(style)
    h.combine(content)
    h.combine(scale)
    h.combine(traits.legibilityWeight.rawValue)
    h.combine(traits.accessibilityContrast.rawValue)
    h.combine(traits.layoutDirection.rawValue)
    h.combine(traits.displayGamut.rawValue)
    let sig = h.finalize()
    let changed = lastTraitSignature != 0 && lastTraitSignature != sig
    if changed {
      shelf.advanceEnvironmentEpoch()
    }
    lastTraitSignature = sig
    return changed
  }

  func currentScale(_ view: SessionView) -> CGFloat {
    max(1, view.window?.windowScene?.screen.scale ?? UIScreen.main.scale)
  }

  // Both jumps and approaching rows cancel competing workers before painting.
  // A jump samples velocity after cancellation. Scrolling supplies its earlier sample.
  private func renderBatch(
    _ rows: [CapturedRow], _ view: SessionView, _ scene: Snapshot, scrollingFast: Bool? = nil,
    installed: (CapturedRow) -> Void
  ) {
    guard let first = rows.first else { return }
    for row in rows { inFlightTokens.removeValue(forKey: row.id)?.cancel() }
    let fast = scrollingFast ?? fastScroll(for: first.id, in: scene)
    let cache = renderCache
    let images = UnsafeMutablePointer<CGImage?>.allocate(capacity: rows.count)
    images.initialize(repeating: nil, count: rows.count)
    defer {
      images.deinitialize(count: rows.count)
      images.deallocate()
    }
    DispatchQueue.concurrentPerform(iterations: rows.count) { i in
      let snap = self.renderSnapshot(rows[i].snapshot, fast: fast)
      images[i] = RowRasterPainter.render(snap, cache: cache)
    }
    for (i, row) in rows.enumerated() {
      guard let image = images[i] else { continue }
      if !fast { shelf.storeRendered(key: row.snapshot.key, image: image) }
      installTile(row, image, view, scene, draft: fast, warmAssets: !fast)
      installed(row)
    }
  }

  private func fastScroll(for row: UInt32, in scene: Snapshot?) -> Bool {
    guard let parent = scene?.parent(row), parent >= 0 else { return false }
    return isExtremeScrollVelocity(UInt32(parent))
  }

  private func renderSingle(
    _ row: CapturedRow, _ view: SessionView, _ scene: Snapshot, scrollingFast: Bool? = nil
  ) -> Bool {
    let fast = scrollingFast ?? fastScroll(for: row.id, in: scene)
    let snap = row.snapshot
    let cached = shelf.cachedImage(for: snap.key)
    let render = cached == nil ? renderSnapshot(snap, fast: fast) : snap
    guard let image = cached ?? RowRasterPainter.render(render, cache: renderCache) else {
      return false
    }
    if scrollingFast == nil {
      inFlightTokens.removeValue(forKey: row.id)?.cancel()
    }
    let draft = render.scale != snap.scale
    if cached == nil && !draft { shelf.storeRendered(key: snap.key, image: image) }
    installTile(row, image, view, scene, draft: draft, warmAssets: !(scrollingFast ?? draft))
    return true
  }

  private func materializeApproaching(view: SessionView, scroll: UIScrollView) {
    guard let scene = view.snapshot else { return }
    let scrollId = UInt32(clamping: scroll.tag)
    let port = scroll.bounds.height
    guard port > 0 else { return }
    let vel = currentScrollVelocity(scrollId)
    let guardBand: CGFloat = max(48, min(1200, vel * 0.025))
    let visMin = scroll.contentOffset.y - guardBand
    let visMax = scroll.contentOffset.y + port + guardBand
    var urgent: [UInt32] = []
    for (rowId, pending) in pendingOffscreenRows where pending.scrollId == scrollId {
      if pending.frame.maxY >= visMin && pending.frame.minY <= visMax {
        urgent.append(rowId)
      }
    }
    guard !urgent.isEmpty else { return }
    // On the main thread during scrolling, keep batch rendering fast (`fastVelocity` at >= 20k pt/s)
    // and prefer off-main results whenever cached.
    let fast = isExtremeScrollVelocity(scrollId)
    let previous = batching
    batching = true
    defer {
      batching = previous
      if !previous {
        dirtyPanes.remove(scrollId)
        orderTiles(scroll, view, scene)
      }
    }
    var batch: [CapturedRow] = []
    for rowId in urgent {
      guard var row = pendingOffscreenRows[rowId]?.captured, let node = scene.node(rowId)
      else { continue }
      if row.snapshot.key.envEpoch != shelf.envEpoch || node.generation != row.generation {
        guard
          let fresh = captureRowIfEligible(
            rowId: rowId, rowNode: node, view: view, snapshot: scene, scale: currentScale(view))
        else {
          restoreNative(rowId, view, scene)
          continue
        }
        row = fresh
      }
      if urgent.count == 1 {
        inFlightTokens.removeValue(forKey: rowId)?.cancel()
        _ = renderSingle(row, view, scene, scrollingFast: fast)
      } else if let cached = shelf.cachedImage(for: row.snapshot.key) {
        installTile(row, cached, view, scene)
      } else {
        batch.append(row)
      }
    }
    renderBatch(batch, view, scene, scrollingFast: fast) { _ in }
    for id in urgent where pendingOffscreenRows[id] != nil { restoreNative(id, view, scene) }
  }

  func isFarOffscreen(rowFrame: CGRect, scroll: UIScrollView?) -> Bool {
    guard let scroll, scroll.bounds.height > 0 else { return false }
    let port = scroll.bounds.height
    let safeMargin: CGFloat = 16
    let visMin = scroll.contentOffset.y - safeMargin
    let visMax = scroll.contentOffset.y + port + safeMargin
    return rowFrame.maxY < visMin || rowFrame.minY > visMax
  }

  private func prepareApply(
    view: SessionView,
    snapshot: Snapshot,
    touched: Set<UInt32>,
    moved: [UInt32],
    removed: [UInt32]
  ) -> (skipped: Set<UInt32>, restored: [UInt32]) {
    let envChanged = syncTraitEnvironment(view)
    var skipped = Set<UInt32>()
    var restored: [UInt32] = []

    func isScroller(_ id: UInt32) -> Bool {
      guard let node = snapshot.node(id) else { return false }
      return node.flags & SceneFlag.scrolls != 0
    }
    for id in activeScrollers.union(lastScrollSample.keys)
    where !isScroller(id) || view.views[id] == nil {
      lastScrollSample[id] = nil
      activeScrollers.remove(id)
      shelf.isScrolling = !activeScrollers.isEmpty
    }

    func restore(_ row: UInt32) {
      for id in retireTile(row) where snapshot.node(id) != nil { restored.append(id) }
    }
    let removedSet = Set(removed).union(moved)
    if !accessElements.isEmpty && snapshot.header.whole != 0 {
      accessElements = accessElements.filter {
        snapshot.node($0.key)?.generation == $0.value.generation
      }
    }
    for (rowId, tile) in activeTiles {
      if scrollOwner(rowId, snapshot) == nil || !removedSet.isDisjoint(with: tile.subtree) {
        restore(rowId)
      }
    }
    for (rowId, pending) in pendingOffscreenRows {
      if scrollOwner(rowId, snapshot) != pending.scrollId
        || pending.captured.subtree.contains(where: { removedSet.contains($0) })
      {
        restore(rowId)
        continue
      }
      // Cancel distant work but keep the row until the scene releases it. Scrolling
      // back need not publish another revision.
      if let scroll = view.views[pending.scrollId] as? UIScrollView, scroll.bounds.height > 0,
        !scroll.bounds.insetBy(dx: 0, dy: -2.5 * scroll.bounds.height).intersects(pending.frame)
      {
        inFlightTokens.removeValue(forKey: rowId)?.cancel()
        cancelWarmAssets(rowId, view: view)
      }
    }
    // Keep hidden pooled tiles cleaned up when a scroll view leaves the scene.
    for (sid, views) in Array(scrollerViewPool) where view.views[sid] == nil || !isScroller(sid) {
      for v in views {
        v.clearForReuse()
        v.removeFromSuperview()
      }
      scrollerViewPool.removeValue(forKey: sid)
    }
    for rowId in removed {
      accessElements.removeValue(forKey: rowId)
      inFlightTokens.removeValue(forKey: rowId)?.cancel()
      cancelWarmAssets(rowId, view: view)
      warmDecodedImages.removeValue(forKey: rowId)
      reportedNaturalSizes.removeValue(forKey: rowId)
    }

    var candidateRows = Set<UInt32>()
    var rowMemo: [UInt32: UInt32] = [:]
    rowMemo.reserveCapacity(min(touched.count, 1024))
    for id in moved.isEmpty ? touched : touched.union(moved) {
      if let rowId = enclosingListRow(id, in: snapshot, memo: &rowMemo) {
        candidateRows.insert(rowId)
      }
    }
    if envChanged { candidateRows.formUnion(activeTiles.keys) }
    guard !candidateRows.isEmpty else { return (skipped, restored) }

    let scale = currentScale(view)
    // Batch cold rows exposed by a jump so they paint in parallel before the frame commits.
    var jumpVisibleBatch: [CapturedRow] = []
    for rowId in candidateRows {
      guard let rowNode = snapshot.node(rowId),
        let captured = captureRowIfEligible(
          rowId: rowId, rowNode: rowNode, view: view, snapshot: snapshot, scale: scale)
      else {
        restore(rowId)
        continue
      }
      // Equal pixels can represent different nodes. Restore displaced descendants even
      // when the only changed record is their old parent (including root promotions).
      if let previous = activeTiles[rowId]?.subtree
        ?? pendingOffscreenRows[rowId]?.captured.subtree,
        previous != captured.subtree
      {
        restore(rowId)
      }
      if let existing = activeTiles[rowId], existing.key == captured.snapshot.key,
        existing.nodeGeneration == rowNode.generation
      {
        skipped.formUnion(captured.subtree)
        continue
      }
      if let cached = shelf.cachedImage(for: captured.snapshot.key) {
        installTile(captured, cached, view, snapshot)
        skipped.formUnion(captured.subtree)
      } else {
        let scrollId = snapshot.parent(rowId)
        let scroll = scrollId >= 0 ? (view.views[UInt32(scrollId)] as? UIScrollView) : nil
        let offscreen = isFarOffscreen(rowFrame: rowNode.frame, scroll: scroll)
        if offscreen && activeTiles[rowId] == nil && scrollId >= 0 {
          // The visibility check covers a refused reservation. Reuse a worker on a move.
          let pending: CapturedRow
          if let prior = pendingOffscreenRows[rowId]?.captured,
            prior.matches(captured), inFlightTokens[rowId] != nil
          {
            pending = prior
          } else {
            enqueueRaster(captured)
            pending = captured
          }
          pendingOffscreenRows[rowId] = PendingRow(
            scrollId: UInt32(scrollId), frame: rowNode.frame, captured: pending)
          for descId in captured.subtree where view.views[descId] != nil {
            view.remove(descId)
          }
          skipped.formUnion(captured.subtree)
        } else if activeTiles[rowId] != nil {
          if shelf.isScrolling {
            enqueueRaster(captured)
            skipped.formUnion(captured.subtree)
          } else {
            restore(rowId)
            enqueueRaster(captured)
          }
        } else {
          if pendingOffscreenRows[rowId] != nil { restore(rowId) }
          if let scroll, scroll.bounds.height > 0 {
            jumpVisibleBatch.append(captured)
          } else if !shelf.isScrolling {
            enqueueRaster(captured)
          }
        }
      }
    }
    if jumpVisibleBatch.count == 1, let row = jumpVisibleBatch.first {
      if renderSingle(row, view, snapshot) {
        skipped.formUnion(row.subtree)
      } else if !shelf.isScrolling {
        enqueueRaster(row)
      }
    } else {
      renderBatch(jumpVisibleBatch, view, snapshot) { skipped.formUnion($0.subtree) }
    }
    return (skipped, restored)
  }

  private func scrollOwner(_ id: UInt32, _ scene: Snapshot) -> UInt32? {
    guard let parent = UInt32(exactly: scene.parent(id)), let node = scene.node(parent),
      node.flags & SceneFlag.scrolls != 0
    else { return nil }
    return parent
  }

  private func enclosingListRow(
    _ id: UInt32, in snapshot: Snapshot, memo: inout [UInt32: UInt32]
  ) -> UInt32? {
    var current = id
    var trail: [UInt32] = []
    var row: UInt32?
    for _ in 0..<64 {
      if let cached = memo[current] {
        row = cached == UInt32.max ? nil : cached
        break
      }
      trail.append(current)
      let parent = snapshot.parent(current)
      guard parent >= 0 else { break }
      let parentId = UInt32(parent)
      if let parentNode = snapshot.node(parentId), parentNode.flags & SceneFlag.scrolls != 0 {
        row = current
        break
      }
      current = parentId
    }
    for visited in trail { memo[visited] = row ?? UInt32.max }
    return row
  }

  struct CapturedRow {
    let id: UInt32
    let generation: UInt32
    let snapshot: RowRasterSnapshot
    let subtree: [UInt32]
    let hitRects: [RowRasterHitRect]
    let decodedImages: DecodedImages
    let pendingAssets: [RowRasterPendingAsset]

    func matches(_ other: CapturedRow) -> Bool {
      generation == other.generation && snapshot.key == other.snapshot.key
    }
  }

  /// Fail closed over the whole subtree. A single unsupported node, flag, side table or
  /// paint keeps the row native, even when all other nodes are static boxes or text (LLP 1238.000 D1).
  func captureRowIfEligible(
    rowId: UInt32,
    rowNode: ExactSceneNode,
    view: SessionView,
    snapshot: Snapshot,
    scale: CGFloat
  ) -> CapturedRow? {
    let rowW = CGFloat(rowNode.width)
    let rowH = CGFloat(rowNode.height)
    guard rowW.isFinite, rowH.isFinite, rowW > 0, rowH > 0, scale.isFinite, scale > 0 else {
      return nil
    }
    let widthPx = Self.clampedPixelDimension(rowW * scale)
    let heightPx = Self.clampedPixelDimension(rowH * scale)
    guard widthPx > 0, heightPx > 0 else { return nil }

    let dark = view.traitCollection.userInterfaceStyle == .dark
    let priorImages = activeTiles[rowId]?.decodedImages
    let warmedImages = warmDecodedImages[rowId]
    var subtree: [UInt32] = []
    var items: [RowRasterDrawItem] = []
    var hitRects: [RowRasterHitRect] = []
    var decodedImages: DecodedImages = [:]
    var pendingAssets: [RowRasterPendingAsset] = []
    var rootOpaque = false
    var digest: UInt64 = 14_695_981_039_346_656_037
    func mix(_ value: UInt64) {
      digest ^= value
      digest = digest &* 1_099_511_628_211
    }

    enum WalkEntry {
      case node(UInt32, CGPoint, CGFloat)
      case popClip
    }
    var stack: [WalkEntry] = [.node(rowId, .zero, 0)]
    while let entry = stack.popLast() {
      guard case .node(let id, let origin, let parentRadius) = entry else {
        items.append(.popClip)
        continue
      }
      guard let n = snapshot.node(id) else { return nil }
      let isBox = n.kind == SceneKind.box.rawValue
      let isText = n.kind == SceneKind.text.rawValue
      let isButton =
        n.kind == SceneKind.button.rawValue || n.kind == SceneKind.pressable.rawValue
      let rect = CGRect(
        x: origin.x + (id == rowId ? 0 : CGFloat(n.x)),
        y: origin.y + (id == rowId ? 0 : CGFloat(n.y)),
        width: CGFloat(n.width),
        height: CGFloat(n.height)
      )
      var resolvedImage: (cgImage: CGImage, mode: RowRasterImageContentMode, radius: CGFloat)?
      var pendingAsset: RowRasterPendingAsset?
      if !isBox && !isText && !isButton {
        // A policy change can invalidate both held pixels and natural sizes at the same generation.
        guard !rowRasterNeedsImageView(view, snapshot, id) else { return nil }
        if let cached = rowRasterCachedAsset(view, snapshot, id, n.generation, rect, scale) {
          resolvedImage = (cached.0, cached.1, cached.2)
          if let natural = cached.3, reportedNaturalSizes[id] != n.generation {
            reportedNaturalSizes[id] = n.generation
            rowRasterReportNaturalSize(view, snapshot, id, n.generation, natural)
          }
        } else if let warmed = warmedImages?[id], warmed.generation == n.generation {
          resolvedImage = (warmed.cgImage, warmed.mode, warmed.radius)
        } else if let iv = view.views[id] as? UIImageView,
          let uiImg = iv.image,
          !uiImg.isSymbolImage,
          uiImg.renderingMode != .alwaysTemplate,
          iv.layer.mask == nil,
          let cg = uiImg.cgImage
        {
          let mode: RowRasterImageContentMode =
            iv.contentMode == .scaleAspectFit
            ? .aspectFit : (iv.contentMode == .scaleAspectFill ? .aspectFill : .fill)
          resolvedImage = (cg, mode, iv.layer.cornerRadius)
        } else if let held = priorImages?[id], held.generation == n.generation {
          resolvedImage = (held.cgImage, held.mode, held.radius)
        } else {
          // Paint the placeholder background now. Swap in a new tile when the bundled or
          // remote image finishes loading and decoding asynchronously.
          pendingAsset = rowRasterPendingAsset(view, snapshot, id, n.generation, rect, scale)
        }
      }
      let isImageNode = resolvedImage != nil || pendingAsset != nil
      guard isBox || isText || isButton || isImageNode else { return nil }
      let effectiveDisqualified =
        isButton ? (Self.disqualifiedFlags & ~SceneFlag.focusable) : Self.disqualifiedFlags
      guard n.flags & effectiveDisqualified == 0 else { return nil }
      // Single O(1) FFI table-mask check (LLP 1250.002 D3).
      let mask = exact_snapshot_node_table_mask(snapshot.raw, id)
      let permitted =
        Self.allowedTableMask | (isImageNode ? Self.imageTableMask : 0)
        | ((isBox || isText || isImageNode) ? (Self.clipRectBit | Self.paintOrderBit) : 0)
        | (isButton ? (Self.slopBit | Self.paintOrderBit) : 0)
      guard (mask & ~permitted) == 0 else { return nil }
      if (mask & Self.paintOrderBit) != 0 {
        guard let po: ExactScenePaintOrder = snapshot.row(id, .paintorder),
          po.rank >= 0, po.rank <= 1, po.isolated == 0
        else { return nil }
      }

      subtree.append(id)
      mix(UInt64(n.kind))
      mix(UInt64(rect.origin.x.bitPattern))
      mix(UInt64(rect.origin.y.bitPattern))
      mix(UInt64(rect.size.width.bitPattern))
      mix(UInt64(rect.size.height.bitPattern))

      if (isButton || (n.flags & SceneFlag.pressable != 0)) && n.flags & SceneFlag.disabled == 0 {
        hitRects.append(RowRasterHitRect(rect: rect, node: id, generation: n.generation))
        mix(UInt64(id) << 32 | UInt64(n.generation))
      }

      var ownClipRadius: CGFloat = 0
      if (mask & Self.paintBit) != 0, var p: ExactScenePaint = snapshot.row(id, .paint) {
        resolveSystemBackground(view, &p)
        let uniformRadii =
          p.top_left_x == p.top_left_y && p.top_left_x == p.top_right_x
          && p.top_left_x == p.bottom_right_x && p.top_left_x == p.bottom_left_x
          && p.top_right_x == p.top_right_y && p.bottom_right_x == p.bottom_right_y
          && p.bottom_left_x == p.bottom_left_y
        guard uniformRadii else { return nil }
        let bgRaw = dark ? p.background_dark : p.background_light
        let fill = bgRaw == 0 ? nil : unpackRGBA(bgRaw)
        let topRaw = dark ? p.top_dark : p.top_light
        let rightRaw = dark ? p.right_dark : p.right_light
        let bottomRaw = dark ? p.bottom_dark : p.bottom_light
        let leftRaw = dark ? p.left_dark : p.left_light
        func border(_ width: Float, _ color: UInt32) -> RowRasterBorderSide {
          RowRasterBorderSide(
            width: CGFloat(max(0, width)), color: width > 0 && color != 0 ? unpackRGBA(color) : nil)
        }
        let topSide = border(p.top, topRaw)
        let rightSide = border(p.right, rightRaw)
        let bottomSide = border(p.bottom, bottomRaw)
        let leftSide = border(p.left, leftRaw)
        let radius = CGFloat(max(0, p.top_left_x))
        if radius > 0
          && ((mask & Self.clipRectBit) != 0 || (isBox && !snapshot.children(id).isEmpty))
        {
          ownClipRadius = radius
        }
        if id == rowId, let fill, fill.a >= 1.0, radius == 0, (mask & Self.clipRectBit) == 0 {
          rootOpaque = true
        }
        mix(UInt64(bgRaw))
        mix(UInt64(topRaw) ^ (UInt64(bottomRaw) << 16))
        mix(UInt64(leftRaw) ^ (UInt64(rightRaw) << 16))
        mix(UInt64(p.top.bitPattern) ^ (UInt64(p.bottom.bitPattern) << 32))
        mix(UInt64(p.left.bitPattern) ^ (UInt64(p.right.bitPattern) << 32))
        mix(UInt64(p.top_left_x.bitPattern))
        if fill != nil || topSide.color != nil || rightSide.color != nil || bottomSide.color != nil
          || leftSide.color != nil
        {
          items.append(
            .styledBox(
              rect: rect,
              fill: fill,
              top: topSide,
              right: rightSide,
              bottom: bottomSide,
              left: leftSide,
              cornerRadius: radius
            )
          )
        }
      }

      var pushedClip = false
      if (mask & Self.clipRectBit) != 0, let c: ExactSceneClipRect = snapshot.row(id, .cliprect) {
        let clipRect = CGRect(
          x: rect.minX + CGFloat(c.x), y: rect.minY + CGFloat(c.y),
          width: CGFloat(c.width), height: CGFloat(c.height))
        items.append(.pushClip(rect: clipRect, cornerRadius: ownClipRadius))
        mix(0x434C_4950)
        mix(UInt64(clipRect.origin.x.bitPattern) ^ (UInt64(clipRect.origin.y.bitPattern) << 1))
        mix(UInt64(clipRect.size.width.bitPattern) ^ (UInt64(clipRect.size.height.bitPattern) << 1))
        mix(UInt64(ownClipRadius.bitPattern))
        pushedClip = true
      }

      if let img = resolvedImage {
        let clipRadius = max(img.radius, parentRadius)
        decodedImages[id] = (n.generation, img.cgImage, img.mode, clipRadius)
        mix(UInt64(bitPattern: Int64(ObjectIdentifier(img.cgImage).hashValue)))
        mix(UInt64(img.cgImage.width) << 32 | UInt64(img.cgImage.height))
        mix(UInt64(img.mode.rawValue))
        mix(UInt64(clipRadius.bitPattern))
        items.append(
          .image(rect: rect, cgImage: img.cgImage, cornerRadius: clipRadius, contentMode: img.mode)
        )
      } else if let pending = pendingAsset {
        pendingAssets.append(pending)
        mix(0x5045_4E44_494E_4721)
        mix(UInt64(pending.kind) | (UInt64(pending.fit) << 8))
        for b in pending.name.utf8 { mix(UInt64(b)) }
      }

      if isText {
        let text = snapshot.text(id)
        let headingSpec = rowRasterHeadingSpec(snapshot, id)
        let fontSize = CGFloat(headingSpec?.size ?? snapshot.font(id) ?? view.font)
        let inkRow: ExactSceneTextColour? =
          (mask & Self.textColourBit) != 0 ? snapshot.row(id, .textcolour) : nil
        let pair = inkRow.map { systemPair(view, $0.light, $0.dark) } ?? (0x0000_00FF, 0xFFFF_FFFF)
        let inkRaw = dark ? pair.1 : pair.0
        let color = unpackRGBA(inkRaw)
        var textStyle = RowRasterTextStyle()
        if (mask & Self.textStyleBit) != 0 {
          guard let parsed = rowRasterTextStyle(snapshot, id) else { return nil }
          textStyle = parsed
        }
        if textStyle.weight == 0, let headingSpec { textStyle.weight = headingSpec.weight }
        // Fail closed to native UIKit when preserved-whitespace text contains tabs (`\t`),
        // since `Typography.swift` configures 8-space tab stops while CoreText defaults to 28 pt.
        if (textStyle.whiteSpace == 1 || textStyle.whiteSpace == 4) && text.contains("\t") {
          return nil
        }
        mix(UInt64(inkRaw))
        mix(UInt64(fontSize.bitPattern))
        mix(
          UInt64(textStyle.weight) | (UInt64(textStyle.alignment) << 12)
            | (UInt64(textStyle.clamp) << 16) | (textStyle.italic ? 1 << 32 : 0)
            | (textStyle.ellipsis ? 1 << 33 : 0) | (textStyle.tabularNums ? 1 << 34 : 0)
            | (textStyle.rtl ? 1 << 35 : 0) | (textStyle.monospace ? 1 << 36 : 0)
            | (UInt64(textStyle.whiteSpace) << 37))
        if let lh = textStyle.lineHeight { mix(UInt64(lh.bitPattern)) }
        for b in text.utf8 { mix(UInt64(b)) }
        items.append(
          .styledText(rect: rect, text: text, fontSize: fontSize, style: textStyle, color: color))
      }

      let kids = snapshot.children(id)
      let orderedKids: [UInt32]
      if kids.count > 1,
        kids.contains(where: {
          (exact_snapshot_node_table_mask(snapshot.raw, $0) & Self.paintOrderBit) != 0
        })
      {
        orderedKids = kids.enumerated().sorted { a, b in
          let ra = (snapshot.row(a.element, .paintorder) as ExactScenePaintOrder?)?.rank ?? 0
          let rb = (snapshot.row(b.element, .paintorder) as ExactScenePaintOrder?)?.rank ?? 0
          return ra == rb ? a.offset < b.offset : ra < rb
        }.map(\.element)
      } else {
        orderedKids = kids
      }
      if pushedClip { stack.append(.popClip) }
      for child in orderedKids.reversed() {
        stack.append(.node(child, rect.origin, ownClipRadius))
      }
    }

    guard !items.isEmpty else { return nil }
    let key = RowRasterKey(
      contentDigest: digest,
      envEpoch: shelf.envEpoch,
      widthPx: widthPx,
      heightPx: heightPx
    )
    let rasterSnap = RowRasterSnapshot(
      key: key,
      sizePt: CGSize(width: rowW, height: rowH),
      scale: scale,
      isOpaque: rootOpaque,
      items: items
    )
    return CapturedRow(
      id: rowId, generation: rowNode.generation,
      snapshot: rasterSnap,
      subtree: subtree,
      hitRects: hitRects,
      decodedImages: decodedImages,
      pendingAssets: pendingAssets
    )
  }

  private func unpackRGBA(_ packed: UInt32) -> RowRasterRGBA {
    RowRasterRGBA(
      r: CGFloat((packed >> 24) & 0xFF) / 255.0,
      g: CGFloat((packed >> 16) & 0xFF) / 255.0,
      b: CGFloat((packed >> 8) & 0xFF) / 255.0,
      a: CGFloat(packed & 0xFF) / 255.0
    )
  }

  func installTile(
    _ row: CapturedRow, _ image: CGImage, _ view: SessionView, _ scene: Snapshot,
    draft: Bool = false, warmAssets: Bool = true
  ) {
    let rowId = row.id
    pendingOffscreenRows.removeValue(forKey: rowId)
    let snap = row.snapshot
    let key = draft && snap.scale > 1 ? draftKey(for: snap) : snap.key
    let placed = view.placement(rowId)
    let parent = placed?.0 ?? view
    let frame = placed?.1 ?? scene.node(rowId)?.frame ?? .zero
    let scrollParentId = scrollOwner(rowId, scene)
    let inserted = activeTiles[rowId]?.view.superview !== parent
    let hostView: RasterRowHostView
    if let old = activeTiles.removeValue(forKey: rowId) {
      shelf.unpin(old.key)
      hostView = old.view
    } else if let scrollParentId,
      var bucket = scrollerViewPool[scrollParentId],
      let reused = bucket.popLast()
    {
      scrollerViewPool[scrollParentId] = bucket
      reused.isHidden = false
      hostView = reused
    } else {
      let v = viewPool.popLast() ?? RasterRowHostView(frame: .zero)
      v.isHidden = false
      hostView = v
    }
    for id in row.subtree where view.views[id] != nil { view.remove(id) }
    hostView.install(
      image: image, scale: draft ? 1 : snap.scale, frame: frame, isOpaque: snap.isOpaque,
      hitRects: row.hitRects,
      onTap: row.hitRects.isEmpty
        ? nil
        : { [weak view] hit in
          guard let view, let current = view.snapshot,
            let node = current.node(hit.node),
            node.generation == hit.generation,
            !current.inert(node.node),
            node.flags & SceneFlag.disabled == 0
          else { return }
          view.dispatchPress(node.node, generation: node.generation, snapshot: current)
        }
    )
    if hostView.superview !== parent {
      parent.addSubview(hostView)
    }
    shelf.pin(key)
    activeTiles[rowId] = ActiveTile(
      key: key, nodeGeneration: row.generation, view: hostView, subtree: row.subtree,
      decodedImages: row.decodedImages)
    if inserted, let scrollParentId {
      if batching {
        dirtyPanes.insert(scrollParentId)
      } else if let scroll = view.views[scrollParentId] as? UIScrollView {
        orderTiles(scroll, view, scene)
      }
    }
    if warmAssets { scheduleAssetWarm(row, view: view) }
  }

  /// Recycled views stay hidden in the scroll view's subview list so CoreAnimation avoids
  /// addSubview/removeFromSuperview hierarchy rebuilds on every retiring row at 96k pt/s.
  @discardableResult
  private func retireTile(_ rowId: UInt32) -> [UInt32] {
    let pending = pendingOffscreenRows.removeValue(forKey: rowId)
    inFlightTokens.removeValue(forKey: rowId)?.cancel()
    deferredAssetRepaints.removeValue(forKey: rowId)
    warmDecodedImages.removeValue(forKey: rowId)
    if let owner { cancelWarmAssets(rowId, view: owner) }
    guard let tile = activeTiles.removeValue(forKey: rowId) else {
      return pending?.captured.subtree ?? []
    }
    shelf.unpin(tile.key)
    tile.view.clearForReuse()
    if let scroll = tile.view.superview as? UIScrollView {
      let sid = UInt32(clamping: scroll.tag)
      var bucket = scrollerViewPool[sid] ?? []
      if bucket.count < 48 {
        tile.view.isHidden = true
        bucket.append(tile.view)
        scrollerViewPool[sid] = bucket
        return tile.subtree
      }
    }
    tile.view.removeFromSuperview()
    if viewPool.count < 64 { viewPool.append(tile.view) }
    return tile.subtree
  }

  // A trait or scroll callback has no revision to mount the fallback for it.
  private func restoreNative(_ id: UInt32, _ view: SessionView, _ scene: Snapshot) {
    retireTile(id)
    let ids = view.mountOrder([id])
    for node in ids { view.update(node, skipAccess: true) }
    var lastView = [ObjectIdentifier: UIView]()
    var lastLayer = [ObjectIdentifier: CALayer]()
    if let parent = scrollOwner(id, scene), let scroll = view.views[parent] {
      let target = view.mountTarget(scroll)
      let key = ObjectIdentifier(target)
      var earlier = Array(view.paintChildren(parent, in: scene).prefix { $0 != id })
      while let child = earlier.popLast() {
        if let sibling = view.views[child] ?? activeTiles[child]?.view {
          guard sibling.superview === target else { continue }
          lastView[key] = sibling
          lastLayer[key] = sibling.layer
          break
        }
        earlier += view.paintChildren(child, in: scene)
      }
    }
    for node in ids {
      view.mount(
        node, ordering: true, tail: false, framing: true,
        lastView: &lastView, lastLayer: &lastLayer)
    }
    view.applyInputGates(Set(ids), scene, scene.inert, scene.inert)
  }

  // Native rows may flatten into several siblings. Move only the tiles between them.
  private func orderTiles(_ scroll: UIScrollView, _ view: SessionView, _ scene: Snapshot) {
    let id = UInt32(clamping: scroll.tag)
    let target = view.mountTarget(scroll)
    var pending = Array(view.paintChildren(id, in: scene).reversed())
    var ordered: [UIView] = []
    while let child = pending.popLast() {
      if let tile = activeTiles[child]?.view, tile.superview === target {
        #if APPEARANCE
          let depth = view.mountedRank(child, scene)
          if tile.layer.zPosition != depth { tile.layer.zPosition = depth }
        #endif
        ordered.append(tile)
      } else if let sibling = view.views[child] {
        if sibling.superview === target { ordered.append(sibling) }
      } else if pendingOffscreenRows[child] == nil {
        pending.append(contentsOf: view.paintChildren(child, in: scene).reversed())
      }
    }
    var live = target.subviews.makeIterator()
    func inOrder(_ sibling: UIView) -> Bool {
      while let next = live.next() {
        if next === sibling { return true }
      }
      return false
    }
    if !ordered.allSatisfy(inOrder) {
      var previous: UIView?
      for sibling in ordered {
        if sibling is RasterRowHostView {
          if let previous {
            target.insertSubview(sibling, aboveSubview: previous)
          } else {
            target.insertSubview(sibling, at: 0)
          }
        }
        previous = sibling
      }
    }
    #if APPEARANCE
      if #available(iOS 26, *), let list = scroll as? SceneScroll,
        list.topEdgeEffect.style == .soft, !list.topEdgeEffect.isHidden
      {
        list.lowerBarContent()
      }
    #endif
  }

  private func repositionActiveTiles(view: SessionView, snapshot: Snapshot) {
    for (rowId, tile) in activeTiles {
      guard let (parent, frame) = view.placement(rowId) else {
        retireTile(rowId)
        continue
      }
      if tile.view.superview !== parent {
        parent.addSubview(tile.view)
        if let pane = scrollOwner(rowId, snapshot) { dirtyPanes.insert(pane) }
      }
      if tile.view.frame != frame {
        tile.view.frame = frame
      }
    }
    for id in dirtyPanes {
      if let scroll = view.views[id] as? UIScrollView { orderTiles(scroll, view, snapshot) }
    }
    dirtyPanes.removeAll(keepingCapacity: true)
  }

  @discardableResult
  func enqueueRaster(_ row: CapturedRow) -> Bool {
    let rowId = row.id
    guard let scene = owner?.snapshot, let parent = scrollOwner(rowId, scene) else { return false }
    let fast = row.snapshot.scale > 1 && isExtremeScrollVelocity(parent)
    let render = renderSnapshot(row.snapshot, fast: fast)
    let draft = render.scale != row.snapshot.scale
    func reserve() -> RowRasterAdmission {
      shelf.reserve(node: rowId, nodeGeneration: row.generation, key: render.key)
    }
    var admission = reserve()
    if case .refusedBudgetDuringScroll = admission {
      shelf.trimUnpinnedForRefill(neededBytes: render.key.alignedByteCount ?? 0)
      admission = reserve()
    }
    let stamp: RowRasterStamp?
    switch admission {
    case .admitted(let ticket): stamp = ticket
    // A full, pinned shelf would leave the pending row without a worker. Paint it off-main
    // outside the shelf to avoid a 20 ms synchronous render when it enters the viewport.
    case .refusedPinnedBudget: stamp = nil
    default: return false
    }
    let expectedEpoch = shelf.envEpoch
    inFlightTokens[rowId]?.cancel()
    let token = RasterCancelToken()
    inFlightTokens[rowId] = token
    let cache = renderCache
    queue.async { [weak self] in
      // If the row scrolled out or was materialized synchronously, cancellation before
      // painting saves the bitmap allocation and glyph rasterization (LLP 1250.002).
      let image = token.isCancelled ? nil : RowRasterPainter.render(render, cache: cache)
      DispatchQueue.main.async {
        guard let self, let owner = self.owner, let scene = owner.snapshot else { return }
        guard let stamp else {
          guard !token.isCancelled, self.inFlightTokens[rowId] === token else { return }
          self.inFlightTokens.removeValue(forKey: rowId)
          guard self.shelf.envEpoch == expectedEpoch, self.scrollOwner(rowId, scene) == parent,
            self.pendingOffscreenRows[rowId]?.captured.matches(row) == true,
            let image, scene.node(rowId)?.generation == row.generation
          else { return }
          self.installTile(row, image, owner, scene, draft: draft, warmAssets: !draft)
          return
        }
        // A charged job must release its reservation even after cancellation.
        let latest = !token.isCancelled && self.inFlightTokens[rowId] === token
        if self.inFlightTokens[rowId] === token {
          self.inFlightTokens.removeValue(forKey: rowId)
        }
        let currentGen = scene.node(rowId)?.generation
        let admitted = self.shelf.finishWorker(
          stamp: stamp, image: draft || !latest ? nil : image, currentNodeGeneration: currentGen)
        // After eviction or cancellation during scrolling, never fall back to painting on
        // the main thread. Only requeue a row if it is still visible in the viewport.
        guard latest, self.shelf.envEpoch == expectedEpoch,
          self.scrollOwner(rowId, scene) == parent
        else { return }
        let pending = self.pendingOffscreenRows[rowId]?.captured.matches(row) == true
        guard let image, currentGen == row.generation else { return }
        if draft {
          if pending { self.installTile(row, image, owner, scene, draft: true, warmAssets: false) }
          return
        }
        guard admitted else { return }
        // Reusing a matching pending capture saves the main thread a costly subtree walk.
        // For replacements, verify the live digest before swapping the tile.
        let tile: CapturedRow
        if pending {
          tile = row
        } else {
          guard let node = scene.node(rowId),
            let fresh = self.captureRowIfEligible(
              rowId: rowId, rowNode: node, view: owner, snapshot: scene, scale: row.snapshot.scale),
            fresh.snapshot.key == stamp.key
          else { return }
          tile = fresh
        }
        // Keep the swap in the current transaction to avoid a nested CATransaction.commit().
        self.installTile(tile, image, owner, scene)
        self.retryDeferredRepaints(view: owner, scene: scene)
      }
    }
    return true
  }
}

// Generic fallbacks when the product does not link `IMAGES` or `TEXT_STYLES` (`P9`). Concrete
// overloads in `Links.swift` outrank these when those capabilities are enabled.
@inline(__always)
private func coordinateImageDecodedBudget<T: UIView>(_: T, limitBytes: Int) {}

@inline(__always)
private func trimImageDecodedCache<T: UIView>(_: T, to targetBytes: Int) {}

@inline(__always)
private func rowRasterTextStyle<T>(_: T, _: UInt32) -> RowRasterTextStyle? { RowRasterTextStyle() }

@inline(__always)
private func rowRasterHeadingTableMask<T>(_: T.Type) -> UInt64 { 0 }

@inline(__always)
private func resolveSystemBackground<T: UIView>(_: T, _: inout ExactScenePaint) {}

private func systemPair(_: some UIView, _ light: UInt32, _ dark: UInt32) -> (UInt32, UInt32) {
  (light, dark)
}

@inline(__always)
private func rowRasterHeadingSpec<T>(_: T, _: UInt32) -> (size: Float, weight: UInt32)? { nil }

@inline(__always)
private func rowRasterNeedsImageView<T: UIView>(_: T, _: Snapshot, _: UInt32) -> Bool { false }

@inline(__always)
private func rowRasterCachedAsset<T: UIView>(
  _: T, _: Snapshot, _: UInt32, _: UInt32, _: CGRect, _: CGFloat
) -> (CGImage, RowRasterImageContentMode, CGFloat, CGSize?)? { nil }

@inline(__always)
private func rowRasterReportNaturalSize<T: UIView>(
  _: T, _: Snapshot, _: UInt32, _: UInt32, _: CGSize
) {}

@inline(__always)
private func rowRasterPendingAsset<T: UIView>(
  _: T, _: Snapshot, _: UInt32, _: UInt32, _: CGRect, _: CGFloat
) -> RowRasterPendingAsset? { nil }

@inline(__always)
private func rowRasterImageTableMask() -> UInt64 {
  #if IMAGES
    (1 << SceneTable.imagesource.rawValue) | (1 << SceneTable.imagestyle.rawValue)
  #else
    0
  #endif
}
