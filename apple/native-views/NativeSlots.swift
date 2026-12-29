@_spi(Host) import ExactAppModules
import Foundation
import ObjectiveC

@MainActor
private final class SlotMount {
  let child: ExactSlotted
  let owner: ExactContentOwnerId
  private enum Offer: Equatable {
    case fallback
    case width(Float)
  }
  private var offered = Offer.fallback
  private var pending: Offer?

  init(_ node: ExactSceneNode, host: SessionView, parent: UInt32) {
    owner = ExactContentOwnerId(node: node.node, generation: node.generation)
    let view = ExactSlotView(frame: .zero)
    child = ExactSlotted(id: UInt64(node.generation) << 32 | UInt64(node.node), view: view)
    #if os(iOS)
      // The applier orders through the nearest mounted scene ancestor.
      view.tag = Int(parent)
    #endif
    view.offer = { [weak self, weak host] width, duringLayout in
      guard let self, let host else { return }
      if duringLayout && self.child.view.superview is SceneNativeViewContainer { return }
      self.schedule(.width(Float(width)), on: host)
    }
  }

  func restoreFallback(on host: SessionView) {
    child.view.removeFromSuperview()
    schedule(.fallback, on: host)
  }

  func detach() {
    child.view.offer = nil
    pending = nil
    child.view.removeFromSuperview()
  }

  // A provider can ask several fitting questions during one layout. Publish only
  // the last width, outside apply and while this generation still holds the view.
  private func schedule(_ offer: Offer, on host: SessionView) {
    if pending != nil {
      pending = offer
      return
    }
    guard offer != offered else { return }
    pending = offer
    queueNativeViewTurn(AppModuleHost.attached(to: host)) { [weak self, weak host] in
      guard let self, let offer = self.pending else { return }
      self.pending = nil
      guard self.offered != offer, let host, let session = host.session,
        host.snapshot?.node(self.owner.node)?.generation == self.owner.generation
      else { return }
      let result: Int32
      switch offer {
      case .fallback:
        result = exact_session_update_owner(session, self.owner, nil)
      case .width(let width):
        var sample = ExactOwnerSample()
        sample.width = width
        sample.height = Float(max(1, self.child.view.intrinsicContentSize.height))
        sample.cover = 1
        result = exact_session_update_owner(session, self.owner, &sample)
      }
      #if os(macOS)
        if result == -2 {
          self.pending = offer
          SlotMount.waitForWorker(self, host)
          return
        }
      #endif
      if result >= 0 {
        self.offered = offer
        if result > 0 { host.take() }
      } else {
        NSLog("Exact refused the slot offer for node %u", self.owner.node)
      }
    }
  }

  #if os(macOS)
    // Only a full worker queue needs a retry. The next drain wakes each
    // live mount once, with the last width it received while waiting.
    private static let key = unsafeBitCast(SlotMount.self, to: UnsafeRawPointer.self)
    private static func waitForWorker(_ mount: SlotMount, _ host: SessionView) {
      if let waiting = objc_getAssociatedObject(host, key) as? NSHashTable<SlotMount> {
        waiting.add(mount)
      } else {
        let waiting = NSHashTable<SlotMount>.weakObjects()
        waiting.add(mount)
        objc_setAssociatedObject(host, key, waiting, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      }
    }

    static func retry(_ host: SessionView) {
      guard let waiting = objc_getAssociatedObject(host, key) as? NSHashTable<SlotMount> else {
        return
      }
      objc_setAssociatedObject(host, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      for mount in waiting.allObjects {
        guard let offer = mount.pending else { continue }
        mount.pending = nil
        mount.schedule(offer, on: host)
      }
    }
  #endif
}

#if os(macOS)
  @MainActor func retryNativeSlotOffers(_ host: SessionView) {
    SlotMount.retry(host)
  }
#endif

@MainActor
private final class NativeSlots {
  // The scene container outlives a deferred factory and a recreated provider.
  static let key = unsafeBitCast(NativeSlots.self, to: UnsafeRawPointer.self)
  static func on(_ container: SceneNativeViewContainer) -> NativeSlots? {
    objc_getAssociatedObject(container, key) as? NativeSlots
  }

  var mounts: [UInt32: SlotMount] = [:]
  fileprivate var order: [UInt64]?
  private var growth = 0

  static func attached(to instance: ExactNativeInstance?) -> NativeSlots? {
    (instance as? ExactSlotInstance)?.slotState as? NativeSlots
  }

  func update(_ host: SessionView, _ id: UInt32, _ container: SceneNativeViewContainer) {
    guard let snapshot = host.snapshot else { return }
    let instance = container.instance as? ExactSlotInstance
    let connecting = instance != nil && instance?.slotState !== self
    var old = mounts
    mounts = [:]
    var assigned: [ExactSlotted] = []
    for node in snapshot.children(id) {
      guard let row = snapshot.node(node) else { continue }
      var mount = old.removeValue(forKey: node)
      if let previous = mount, previous.owner.generation != row.generation {
        previous.detach()
        mount = nil
      }
      let current = mount ?? SlotMount(row, host: host, parent: id)
      mounts[node] = current
      // Restore fallback above the new provider, even if the old one kept the view.
      if connecting || instance == nil { mount?.restoreFallback(on: host) }
      publish(row.frame, to: current, in: container)
      assigned.append(current.child)
    }
    for mount in old.values { mount.detach() }
    let ids = assigned.map(\.id)
    if order != ids || connecting {
      order = ids
      growth = 0
      instance?.slotState = self
      instance?.slotChange(assigned)
    }
  }

  func publish(_ frame: CGRect, to mount: SlotMount, in container: SceneNativeViewContainer) {
    let view = mount.child.view
    if view.intrinsicContentSize != frame.size { growth = 0 }
    view.publish(frame.size)
    if view.superview == nil { container.addSubview(view) }
    if view.superview === container, view.frame != frame { view.frame = frame }
  }

  func accepts(_ size: CGSize, after last: CGSize, tag: String) -> Bool {
    guard last.height > 0, size.width == last.width, size.height > last.height else {
      growth = 0
      return true
    }
    growth += 1
    if growth == 2 { NSLog("Exact stopped repeated height growth in %@", tag) }
    return growth <= 1
  }

  func resetGrowth() { growth = 0 }
}

@MainActor func assignNativeSlots(
  _ host: SessionView, _ id: UInt32, _ container: SceneNativeViewContainer
) {
  let state: NativeSlots
  if let existing = NativeSlots.on(container) {
    state = existing
  } else {
    guard container.instance is ExactSlotInstance || host.snapshot?.firstChild(id) != nil
    else { return }
    state = NativeSlots()
    objc_setAssociatedObject(container, NativeSlots.key, state, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  state.update(host, id, container)
}

@MainActor func retireNativeSlots(_ container: SceneNativeViewContainer) {
  guard let state = NativeSlots.on(container) else { return }
  for mount in state.mounts.values { mount.detach() }
  (container.instance as? ExactSlotInstance)?.slotState = nil
  objc_setAssociatedObject(container, NativeSlots.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func updateSlotHeights(_ host: SessionView, _ revision: Revision) {
  guard let snapshot = host.snapshot else { return }
  for row in revision.nodes {
    guard let id = UInt32(exactly: snapshot.parent(row.node)),
      let container = host.views[id] as? SceneNativeViewContainer,
      let state = NativeSlots.on(container),
      let mount = state.mounts[row.node], mount.owner.generation == row.generation
    else { continue }
    state.publish(row.frame, to: mount, in: container)
  }
}

@MainActor func nativeSlot(
  _ host: SessionView, _ child: UInt32, _ parent: ExactNativeView, _ frame: inout CGRect
) -> ExactNativeView? {
  guard let container = parent as? SceneNativeViewContainer,
    let state = NativeSlots.on(container), let snapshot = host.snapshot
  else { return nil }
  var at = child
  while true {
    if let mount = state.mounts[at], let row = snapshot.node(at) {
      frame.origin.x -= CGFloat(row.x)
      frame.origin.y -= CGFloat(row.y)
      return mount.child.view
    }
    guard let next = UInt32(exactly: snapshot.parent(at)), host.views[next] == nil else {
      return nil
    }
    at = next
  }
}

@MainActor func resetSlotGrowth(_ instance: ExactNativeInstance) {
  NativeSlots.attached(to: instance)?.resetGrowth()
}

@MainActor func acceptsSlotHeight(
  _ instance: ExactNativeInstance?, _ size: CGSize, _ last: CGSize, _ tag: String
) -> Bool {
  NativeSlots.attached(to: instance)?.accepts(size, after: last, tag: tag) ?? true
}

#if os(iOS)
  @MainActor func visitNativeSlots(
    _ view: ExactNativeView, _ visit: (UInt32, ExactNativeView) -> Void
  ) -> Bool {
    guard let container = view as? SceneNativeViewContainer, let state = NativeSlots.on(container)
    else { return false }
    for key in state.order ?? [] {
      let id = UInt32(truncatingIfNeeded: key)
      guard let mount = state.mounts[id] else { continue }
      let slot = mount.child.view
      slot.accessibilityContainerType = .semanticGroup
      visit(id, slot)
    }
    return true
  }
#endif
