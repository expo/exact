@_spi(Host) import ExactAppModules
import Foundation

@MainActor
private final class SlotMount {
  let child: ExactSlotted
  let owner: ExactContentOwnerId
  private var offered: Float?
  private var pending: Float?

  init(_ node: ExactSceneNode, host: SessionView) {
    owner = ExactContentOwnerId(node: node.node, generation: node.generation)
    let view = ExactSlotView(frame: .zero)
    child = ExactSlotted(id: UInt64(node.generation) << 32 | UInt64(node.node), view: view)
    view.offer = { [weak self, weak host] width in
      guard let self, let host else { return }
      self.schedule(Float(width), on: host)
    }
  }

  func detach() {
    child.view.offer = nil
    pending = nil
    child.view.removeFromSuperview()
  }

  // A provider can ask several fitting questions during one layout. Publish only
  // the last width, outside apply and while this generation still holds the view.
  private func schedule(_ width: Float, on host: SessionView) {
    if pending != nil {
      pending = width
      return
    }
    guard width != offered else { return }
    pending = width
    queueNativeViewTurn(AppModuleHost.attached(to: host)) { [weak self, weak host] in
      guard let self, let width = self.pending else { return }
      self.pending = nil
      guard self.offered != width, let host, let session = host.session,
        host.snapshot?.node(self.owner.node)?.generation == self.owner.generation
      else { return }
      var sample = ExactOwnerSample()
      sample.width = width
      sample.height = Float(max(1, self.child.view.intrinsicContentSize.height))
      sample.cover = 1
      let result = exact_session_update_owner(session, self.owner, &sample)
      if result == -2 {
        self.schedule(width, on: host)
      } else if result >= 0 {
        self.offered = width
        if result > 0 { host.take() }
      } else {
        NSLog("Exact refused the slot width %g for node %u", width, self.owner.node)
      }
    }
  }
}

@MainActor
private final class NativeSlots {
  var mounts: [UInt32: SlotMount] = [:]
  private var order: [UInt64]?
  private var growth = 0

  static func attached(to instance: ExactNativeInstance?) -> NativeSlots? {
    (instance as? ExactSlotInstance)?.slotState as? NativeSlots
  }

  func update(_ host: SessionView, _ id: UInt32, _ instance: ExactSlotInstance) {
    guard let snapshot = host.snapshot else { return }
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
      let current = mount ?? SlotMount(row, host: host)
      mounts[node] = current
      publish(row.frame.size, to: current)
      assigned.append(current.child)
    }
    for mount in old.values { mount.detach() }
    let ids = assigned.map(\.id)
    guard order != ids else { return }
    order = ids
    growth = 0
    instance.slotChange(assigned)
  }

  func publish(_ size: CGSize, to mount: SlotMount) {
    if mount.child.view.intrinsicContentSize != size { growth = 0 }
    mount.child.view.publish(size)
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
  _ host: SessionView, _ id: UInt32, _ instance: ExactNativeInstance?
) {
  guard let instance = instance as? ExactSlotInstance else { return }
  let state: NativeSlots
  if let existing = NativeSlots.attached(to: instance) {
    state = existing
  } else {
    state = NativeSlots()
    instance.slotState = state
  }
  state.update(host, id, instance)
}

@MainActor func retireNativeSlots(_ instance: ExactNativeInstance?) {
  guard let state = NativeSlots.attached(to: instance) else { return }
  for mount in state.mounts.values { mount.detach() }
  (instance as? ExactSlotInstance)?.slotState = nil
}

@MainActor func updateSlotHeights(_ host: SessionView, _ revision: Revision) {
  guard let snapshot = host.snapshot else { return }
  for row in revision.nodes {
    guard let id = UInt32(exactly: snapshot.parent(row.node)),
      let container = host.views[id] as? SceneNativeViewContainer,
      let state = NativeSlots.attached(to: container.instance),
      let mount = state.mounts[row.node], mount.owner.generation == row.generation
    else { continue }
    state.publish(row.frame.size, to: mount)
  }
}

@MainActor func nativeSlot(
  _ host: SessionView, _ child: UInt32, _ parent: ExactNativeView, _ frame: inout CGRect
) -> ExactNativeView? {
  guard let container = parent as? SceneNativeViewContainer,
    let state = NativeSlots.attached(to: container.instance), let snapshot = host.snapshot
  else { return nil }
  var at = child
  while true {
    if let mount = state.mounts[at], let row = snapshot.node(at) {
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
