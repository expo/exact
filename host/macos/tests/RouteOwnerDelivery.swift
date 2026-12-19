struct ExactContentOwnerId {
  var node: UInt32
  var generation: UInt32
}

struct ExactSafeAreaInsets {
  var top, right, bottom, left: Float
}

struct ExactOwnerSample {
  var width, height: Float
  var safe_area: ExactSafeAreaInsets
  var cover: UInt32
}

final class Snapshot {
  var generation: UInt32 = 1
  func node(_ id: UInt32) -> ExactContentOwnerId? {
    ExactContentOwnerId(node: id, generation: generation)
  }
}

final class DeliverySheet: NSWindow {
  weak var presenter: NSWindow?
  override var sheetParent: NSWindow? { presenter }
}

let macCoreOffMain = false

@MainActor func refreshNavigationInsets(_ view: SessionView, route: UInt32) {
  view.refreshed.append(route)
}

final class SessionView: NSView {
  var routeOwners = AppRouteOwners()
  var refreshed: [UInt32] = []
  var takes = 0
  func take() { takes += 1 }
  let pageZoom = MacPageZoom()
  let retired = false
  let snapshot: Snapshot? = Snapshot()
  var session: UnsafeMutableRawPointer? { Unmanaged.passUnretained(self).toOpaque() }
  var full = false
  var result: Int32 = 1
  var received: [Float?] = []
  var samples: [ExactOwnerSample] = []
}

func exact_session_update_owner(
  _ session: UnsafeMutableRawPointer, _ id: ExactContentOwnerId,
  _ value: UnsafePointer<ExactOwnerSample>?
) -> Int32 {
  let host = Unmanaged<SessionView>.fromOpaque(session).takeUnretainedValue()
  precondition(host.snapshot?.generation == id.generation)
  guard !host.full else { return -2 }
  host.received.append(value?.pointee.width)
  if let value { host.samples.append(value.pointee) }
  return host.result
}

@MainActor func checkDelivery() {
  _ = NSApplication.shared
  let host = SessionView()
  func window() -> DeliverySheet {
    DeliverySheet(
      contentRect: NSMakeRect(0, 0, 400, 300), styleMask: .borderless, backing: .buffered,
      defer: false)
  }
  let document = window()
  document.contentView = host
  defer { document.contentView = nil }
  let outer = window()
  let sheet = window()
  outer.presenter = host.window
  sheet.presenter = outer
  let snapshot = host.snapshot!
  let pane = AppRoutePane(frame: NSRect(x: 0, y: 0, width: 400, height: 300))
  sheet.contentView = pane
  var owner = snapshot.node(7)!
  host.routeOwners.mounts[owner.node] = .init(generation: owner.generation, pane: pane)
  func update(_ width: CGFloat?) -> Int32? {
    if let width { sheet.setContentSize(CGSize(width: width, height: 300)) }
    return host.routeOwners.update(host, owner, content: width == nil ? nil : pane)
  }
  func refuse(_ width: CGFloat?) {
    host.full = true
    precondition(update(width) == -2)
  }
  func retry() {
    host.full = false
    host.routeOwners.retry(host)
  }
  precondition(host.reportRoute(owner, content: pane))
  precondition(host.takes == 1 && host.refreshed.isEmpty)
  host.full = true
  precondition(update(410) == -2 && update(420) == -2)
  retry()
  precondition(host.received == [400, 420])
  host.full = true
  precondition(update(440) == -2 && update(420) == nil)
  retry()
  precondition(host.received == [400, 420])
  refuse(nil)
  retry()
  precondition(update(420) == 1 && update(420) == nil)
  precondition(host.received == [400, 420, nil, 420])
  refuse(nil)
  snapshot.generation += 1
  host.routeOwners.retainMounted(snapshot)
  retry()
  precondition(update(nil) == nil && update(420) == nil)
  owner = snapshot.node(7)!
  host.routeOwners.mounts[owner.node] = .init(generation: owner.generation, pane: pane)
  precondition(update(420) == 1)
  precondition(host.received == [400, 420, nil, 420, 420])

  host.received.removeAll()
  sheet.setContentSize(CGSize(width: 460, height: 300))
  host.result = -1
  host.reportRoute(owner, content: pane)
  precondition(host.received == [460] && host.takes == 1 && host.refreshed.isEmpty)

  // An idle measurement or withdrawal can change clearance without a new scene.
  host.result = 0
  for content in [pane, nil] {
    precondition(host.reportRoute(owner, content: content))
    precondition(host.refreshed == [owner.node])
    host.refreshed.removeAll()
    precondition(!host.reportRoute(owner, content: content))
    precondition(host.takes == 1 && host.refreshed.isEmpty)
  }
  precondition(host.received == [460, 460, nil])

  // AppKit can change the pane between a rejected report and the next layout callback.
  refuse(475)
  sheet.setContentSize(CGSize(width: 520, height: 320))
  pane.additionalSafeAreaInsets = NSEdgeInsets(top: 17, left: 0, bottom: 9, right: 44)
  pane.layoutSubtreeIfNeeded()
  precondition(pane.safeAreaInsets.right == 44, "missing AppKit inset")
  retry()
  let latest = host.samples.last!
  precondition(latest.width == 520 && latest.height == 320, "replayed old sheet size")
  precondition(
    latest.safe_area.top == 17 && latest.safe_area.right == 44
      && latest.safe_area.bottom == 9 && latest.safe_area.left == 0, "replayed old sheet insets")

  let count = host.received.count
  // A later callback for the same layout, and a resize back to the last
  // admitted size before retry, each cost zero owner writes.
  precondition(host.routeOwners.update(host, owner, content: pane) == nil)
  refuse(575)
  sheet.setContentSize(CGSize(width: 520, height: 320))
  retry()
  precondition(host.received.count == count)
  // Inset-only changes can switch sides while a resize is waiting.
  refuse(575)
  host.routeOwners.retry(host)
  pane.additionalSafeAreaInsets = NSEdgeInsets(top: 0, left: 44, bottom: 9, right: 0)
  pane.layoutSubtreeIfNeeded()
  retry()
  let moved = host.samples.last!
  precondition(host.received.count == count + 1 && moved.width == 575)
  precondition(moved.safe_area.left == 44 && moved.safe_area.right == 0 && moved.safe_area.top == 0)
  // A covered page stays mounted but the next sample belongs to the pushed page.
  refuse(577)
  host.routeOwners.stopMeasuring(owner)
  retry()
  precondition(host.received.count == count + 1, "replayed a covered page")
  // The child can stay connected to its sheet while its ancestor detaches.
  refuse(578)
  outer.presenter = nil
  retry()
  precondition(host.received.count == count + 1, "measured a detached sheet")
  outer.presenter = host.window
  // A different pane can host the same live generation.
  refuse(580)
  let other = AppRoutePane(frame: pane.frame)
  let replacement = window()
  replacement.presenter = outer
  replacement.contentView = other
  precondition(pane.window === sheet && other.window === replacement)
  host.routeOwners.mounts[owner.node] = .init(generation: owner.generation, pane: other)
  retry()
  precondition(host.received.count == count + 1, "replayed a replaced pane")
  precondition(host.routeOwners.update(host, owner, content: other) == 0)
  precondition(host.samples.last!.safe_area.left == 0)
  refuse(nil)
  host.routeOwners.mounts[owner.node] = nil
  outer.presenter = nil
  host.routeOwners.stopMeasuring(owner)
  retry()
  precondition(host.received.count == count + 3 && host.received.last! == nil)
}
MainActor.assumeIsolated { checkDelivery() }
