import AppKit

/// What `app-region` says of a box: whether its empty space moves the window (LLP 1252).
enum MacWindowRegion {
  case around, drag, noDrag
  /// The box needs a view that takes the presses on its empty space.
  var hits: Bool { self != .around }
}

func macWindowRegion(_ snapshot: Snapshot, _ id: UInt32) -> MacWindowRegion {
  let row: ExactSceneAuthored? = snapshot.row(id, .authored)
  let state = row?.state ?? 0
  return state & macRegionDrag != 0 ? .drag : state & macRegionNoDrag != 0 ? .noDrag : .around
}

@MainActor func applyMacWindowRegion(_ view: NSView, _ snapshot: Snapshot, _ id: UInt32) {
  (view as? SceneBoxView)?.windowRegion = macWindowRegion(snapshot, id)
}

func macKeepsTextPress(_ snapshot: Snapshot, _ id: UInt32) -> Bool {
  let row: ExactSceneText? = snapshot.row(id, .text)
  return (row?.selectable ?? 0) != 0
}

/// Whether a press on `hit` moves the window, or nil outside every region. The nearest region
/// decides, unless a control or `taker`, the view that listens for the press, is nearer.
@MainActor func macMovesWindow(_ hit: NSView?, unless taker: NSView? = nil) -> Bool? {
  guard let hit, hit.window is ExactWindow else { return nil }
  for view in sequence(first: hit, next: \.superview) {
    if view is NSControl || view is NSText { return false }
    let box = view as? SceneBoxView
    if let region = box?.windowRegion, region.hits { return region == .drag }
    if view === taker || box?.keepsPress == true { return false }
  }
  return nil
}

extension ExactWindow {
  /// Look ahead without taking the release away from the view that owns the click.
  func startsRegionDrag(_ event: NSEvent) -> Bool {
    guard event.type == .leftMouseDown, !event.modifierFlags.contains(.control),
      event.belongs(to: self), attachedSheet == nil, let host = sessionView,
      host.activePointerRoot(in: self) != nil,
      hasHiddenWindowButtons || contentLayoutRect.contains(event.locationInWindow),
      macMovesWindow(host.contentHit(at: event.locationInWindow)) == true
    else { return false }
    let wasKey = isKeyWindow
    let start = event.locationInWindow
    // AppKit can send small movements during a click. Leave the release for normal dispatch.
    while (!wasKey || isKeyWindow) && attachedSheet == nil
      && host.activePointerRoot(in: self) != nil
    {
      guard
        let next = nextEvent(
          matching: [.leftMouseDragged, .leftMouseUp], until: Date(timeIntervalSinceNow: 0.05),
          inMode: .eventTracking, dequeue: false)
      else {
        if !isVisible || NSEvent.pressedMouseButtons & 1 == 0 { return false }
        continue
      }
      guard next.belongs(to: self), next.type == .leftMouseDragged else { return false }
      let point = next.locationInWindow
      if point.startsDrag(from: start) {
        performDrag(with: event)
        return true
      }
      _ = nextEvent(matching: .leftMouseDragged, until: nil, inMode: .eventTracking, dequeue: true)
    }
    return false
  }
}
