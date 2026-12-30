private func windowRotorName(_ value: String) -> String? {
  guard let window = RotorWindow(value), !window.matches.isEmpty else { return nil }
  return window.name
}

private var rotorSearchKey: UnsafeRawPointer {
  unsafeBitCast(RotorWindow.Match.self, to: UnsafeRawPointer.self)
}

@MainActor private func cancelRotor(_ host: SessionView) {
  objc_setAssociatedObject(host, rotorSearchKey, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor private func searchWindowRotor(
  _ scroll: SceneScrollView, _ rotor: ListRotor,
  _ query: NSAccessibilityCustomRotor.SearchParameters
) -> NSAccessibilityCustomRotor.ItemResult? {
  guard let host = scroll.host, let session = host.session else { return nil }
  let list = rotor.list
  let token = NSObject()
  objc_setAssociatedObject(host, rotorSearchKey, token, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  func active() -> Bool {
    objc_getAssociatedObject(host, rotorSearchKey) as? NSObject === token
  }
  defer { if active() { cancelRotor(host) } }

  @MainActor func current() -> (Snapshot, RotorWindow)? {
    guard active(), host.session == session, scroll.nodeGeneration == rotor.generation,
      let scene = scroll.rotorScene, let window = RotorWindow(listRotorName(scene, list)),
      window.name == rotor.label, window.positions.count == scene.childCount(list)
    else { return nil }
    return (scene, window)
  }
  guard let (initial, window) = current() else { return nil }
  let next = query.searchDirection == .next
  var from = next ? -1 : window.count
  if let start = query.currentItem?.targetElement {
    for (row, position) in zip(initial.children(list), window.positions) where position >= 0 {
      if scroll.rotorElements(row, initial, host).contains(where: { $0 as AnyObject === start }) {
        from = position
        break
      }
    }
  }

  let clip = scroll.contentView
  let origin = clip.scrollPosition
  let deadline = Date().addingTimeInterval(1)
  @MainActor func move(_ point: CGPoint) {
    let revision = host.snapshot?.header.revision
    clip.scrollToPosition(point)
    guard active() else { return }
    host.enqueueMacScroll(scroll, allowQuiet: false, interactive: false)
    host.flushMacScrollReports(finishedOnly: true)
    // AppKit asks for a concrete element synchronously, even in its token loader.
    // Let the worker publish the new window and allow another query to supersede us.
    while macCoreOffMain, active(), !host.retired, host.snapshot?.header.revision == revision,
      Date() < deadline
    {
      _ = RunLoop.main.run(mode: .default, before: deadline)
    }
  }

  var (scene, shown) = (initial, window)
  for i in window.matches.indices {
    let index = next ? i : window.matches.count - 1 - i
    let position = window.matches[index].position
    guard next ? position > from : position < from else { continue }
    var seeks = 0
    while let top = shown.matches[index].top {
      if let offset = shown.positions.firstIndex(of: position) {
        let row = scene.children(list)[offset]
        let stops = scroll.rotorElements(row, scene, host)
        guard let result = scroll.rotorResult(stops, query.filterString) else { break }
        let box = host.placement(row, in: scene)
        if clip.bounds.intersects(box.parent.convert(box.frame, to: clip)) { return result }
      }
      // The measured leading edge can differ from the estimate used for the jump.
      let axis = scroll.mainAxis()
      guard axis.valid, seeks < 4, Date() < deadline else { return nil }
      seeks += 1
      let offset = axis.across && scrollsLeft(host, list) ? axis.maximum - top : top
      let target = min(axis.maximum, max(0, offset))
      var point = axis.position
      if axis.across { point.x = target } else { point.y = target }
      move(point)
      guard let updated = current(), updated.1.sameOrder(as: window) else { return nil }
      (scene, shown) = updated
    }
  }
  if active(), clip.scrollPosition != origin { move(origin) }
  return nil
}
