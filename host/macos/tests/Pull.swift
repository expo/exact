struct ExactSceneTarget {
  let revision: UInt64, node: UInt32, generation: UInt32
}
enum SceneNativeEvent: UInt32 { case refresh = 28 }
enum SceneTable { case paint, scrollplacement, chrome, refresh, site }
struct ExactSceneRefresh { let flags: UInt32 }

extension SessionView {
  var retired: Bool { false }
}

@MainActor func postAppNativeEvent(
  _ session: UnsafeMutableRawPointer, _ target: ExactSceneTarget, _ kind: UInt32, _ value: String,
  _ scene: Snapshot
) -> Bool {
  guard kind == SceneNativeEvent.refresh.rawValue else { return false }
  let host = Unmanaged<SessionView>.fromOpaque(session).takeUnretainedValue()
  precondition(scene === host.snapshot && target.revision == scene.header.revision)
  precondition(target.node == 55 && target.generation == scene.generation)
  precondition(kind == SceneNativeEvent.refresh.rawValue && value.isEmpty)
  host.changes.append(1)
  return true
}

@MainActor func checkRowGestures(in root: NSView) {
  let host = SessionView()
  let snapshot = host.snapshot!
  let scroll = SceneScrollView(nodeId: 55, frame: NSRect(x: 0, y: 0, width: 200, height: 100))
  root.addSubview(scroll)
  defer { scroll.removeFromSuperview() }
  scroll.host = host
  host.views[55] = scroll
  scroll.updateExtent(CGSize(width: 200, height: 500))
  root.layoutSubtreeIfNeeded()
  func publish(_ flags: UInt32) {
    snapshot.refresh = ExactSceneRefresh(flags: flags)
    MacRefreshControl.sync(scroll, 55, snapshot)
  }
  func wheel(_ phase: CGScrollPhase, _ y: Int32 = 0, x: Int32 = 0) {
    let raw = CGEvent(
      scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2,
      wheel1: y, wheel2: x, wheel3: 0)!
    raw.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase.rawValue))
    scroll.scrollWheel(with: NSEvent(cgEvent: raw)!)
  }
  publish(2)
  wheel(.began, 4)
  wheel(.ended)
  wheel(.began, 100)
  wheel(.cancelled)
  wheel(.began, 100, x: 200)
  wheel(.ended)
  wheel(.began, 100)
  snapshot.generation += 1
  wheel(.ended)
  publish(3)
  wheel(.began, 100)
  wheel(.ended)
  precondition(host.changes.isEmpty)
  publish(2)
  wheel(.began)
  wheel(.changed, 40)
  wheel(.changed, 40)
  wheel(.ended)
  wheel(.ended)
  precondition(host.changes == [1])
  publish(0)
  precondition(scroll.pull == nil)

  scroll.resetForRecycle(oldId: 55, newId: 56, host: host)
  host.views = [56: scroll]
  snapshot.childIds[56] = [57, 58, 59, 60]
  snapshot.frames[56] = scroll.bounds
  for sign: Int32 in [1, -1] {
    host.changes = []
    for (i, item) in [(0, 50), (50, 200), (250, 55), (305, 65)].enumerated() {
      let x = sign == 1 ? item.0 : 200 - item.0 - item.1
      snapshot.frames[57 + UInt32(i)] = CGRect(x: x, y: 0, width: item.1, height: 100)
    }
    scroll.updateExtent(CGSize(width: 370, height: 100))
    let closed: CGFloat = sign == 1 ? 50 : 120
    let actions = scroll.accessibilityCustomActions()!
    precondition(actions.map(\.name) == ["Pin", "Reset", "Delete"])
    precondition(scroll.contentView.scrollPosition.x == closed)
    wheel(.began, x: 160 * sign)
    wheel(.cancelled)
    precondition(scroll.contentView.scrollPosition.x == closed && host.changes.isEmpty)
    wheel(.began, x: 160 * sign)
    snapshot.generation += 1
    precondition(actions[2].handler?() == false)
    wheel(.ended)
    precondition(scroll.contentView.scrollPosition.x == closed && host.changes.isEmpty)
    scroll.updateExtent(CGSize(width: 370, height: 100))
    wheel(.began, x: 160 * sign)
    wheel(.ended)
    precondition(scroll.contentView.scrollPosition.x == closed && host.changes == [57])
    wheel(.began, x: -160 * sign)
    wheel(.ended)
    precondition(scroll.contentView.scrollPosition.x == (sign == 1 ? 170 : 0))
    precondition(host.changes == [57])
    let button = NSButton(title: "Delete", target: host, action: #selector(host.discard))
    button.frame = snapshot.frames[59]!
    scroll.flippedDoc.addSubview(button)
    let box = button.convert(button.bounds, to: scroll)
    precondition(scroll.bounds.contains(box))
    button.performClick(nil)
    precondition(host.changes == [57, 59])
    button.removeFromSuperview()
    precondition(scroll.accessibilityCustomActions()?[1].handler?() == true)
    precondition(host.changes == [57, 59, 60] && scroll.contentView.scrollPosition.x == closed)
  }
}

struct ExactSceneSite {
  let grouped_edges: UInt32 = 256 | 512 | (1 << 11)
}
extension Snapshot {
  func name(_ id: UInt32) -> String { [57: "Pin", 59: "Delete", 60: "Reset"][id] ?? "" }
  func inert(_ id: UInt32) -> Bool { false }
  func acceptsTarget(_ id: UInt32, generation: UInt32) -> Bool { generation == self.generation }
}
extension SessionView {
  @objc func discard() { _ = performAccessiblePress(59) }
  func performAccessiblePress(_ id: UInt32) -> Bool {
    changes.append(Double(id))
    return true
  }
}
