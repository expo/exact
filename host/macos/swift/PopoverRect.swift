typealias MacSourceRect = CGRect

func macSourceRect(_ p: UnsafePointer<Double>?) -> CGRect? {
  p.map { CGRect(x: $0[0], y: $0[1], width: $0[2], height: $0[3]) }
}

/// Keep the last visible position in the window while a resize hides the source.
private final class MacRectAnchor: NSObject {
  private weak var source: NSView?
  let rect: CGRect
  private var layoutFrame: CGRect?
  private var restore: [() -> Void] = []
  var moved: (() -> Void)?

  init?(_ host: SessionView, _ id: UInt32, _ snapshot: Snapshot, _ rect: CGRect) {
    self.rect = rect
    if let view = host.views[id] {
      source = view
    } else {
      guard let node = snapshot.node(id), snapshot.tier(node) == .nothing else { return nil }
      let place = host.placement(id, in: snapshot)
      source = place.parent
      layoutFrame = place.frame
    }
  }

  func refresh(_ host: SessionView, _ id: UInt32, _ snapshot: Snapshot) -> Bool {
    guard let source, source.window != nil else { return false }
    guard layoutFrame != nil else { return host.views[id] === source }
    let place = host.placement(id, in: snapshot)
    layoutFrame = place.frame
    return place.parent === source
  }

  func watch() {
    guard let source else { return }
    for view in sequence(first: source, next: \.superview) {
      if !view.postsFrameChangedNotifications {
        view.postsFrameChangedNotifications = true
        restore.append { [weak view] in view?.postsFrameChangedNotifications = false }
      }
      if !view.postsBoundsChangedNotifications {
        view.postsBoundsChangedNotifications = true
        restore.append { [weak view] in view?.postsBoundsChangedNotifications = false }
      }
      for event in [NSView.boundsDidChangeNotification, NSView.frameDidChangeNotification] {
        NotificationCenter.default.addObserver(
          self, selector: #selector(move), name: event, object: view)
      }
    }
  }

  deinit {
    NotificationCenter.default.removeObserver(self)
    for reset in restore { reset() }
  }

  @objc private func move() { moved?() }

  func visible() -> MacPopoverHost.Anchor? {
    guard let source, let surface = source.window?.contentView, !source.isHiddenOrHasHiddenAncestor,
      [rect.origin.x, rect.origin.y, rect.width, rect.height].allSatisfy(\.isFinite),
      rect.size.width > 0, rect.size.height > 0
    else { return nil }
    let bounds = layoutFrame ?? source.bounds
    let y = source.isFlipped ? bounds.minY + rect.minY : bounds.maxY - rect.maxY
    let local = CGRect(x: bounds.minX + rect.minX, y: y, width: rect.width, height: rect.height)
    let part = local.intersection(bounds).intersection(source.visibleRect)
    guard !part.isEmpty else { return nil }
    return (surface, source.convert(part, to: surface))
  }
}

func applyMacSourceRect(
  _ command: MacDialogCommand, _ dialogs: MacDialogHost, _ host: SessionView, _ snapshot: Snapshot
) -> Bool {
  guard let rect = command.sourceRect else { return false }
  let id = command.target
  let source = command.source
  guard !snapshot.inert(source), let track = MacRectAnchor(host, source, snapshot, rect),
    let anchor = track.visible()
  else {
    NSLog(
      "Exact refused sourceRect. Give a finite rectangle with positive size visible in the source.")
    return true
  }
  dialogs.finishPendingHide(id)
  let open = dialogs.isOpenDialog(id)
  if !open {
    dialogs.showDialog(id, invoker: source, explicit: true, at: anchor)
  }
  guard let opening = dialogs.stack.first(where: { $0.node == id && $0.kind == 3 }) else {
    return true
  }
  let panel = dialogs.nativePopovers.panel(id)
  let overlay = dialogs.openBackgroundOverlays[id]
  if open {
    moveMacPopover(
      snapshot, id, source, anchor, macPopoverEdge(snapshot, id, source, anchor.view), overlay,
      panel)
  }
  track.moved = { [weak host, weak track, weak panel, weak overlay] in
    guard let next = host?.snapshot, let box = track?.visible() else { return }
    if let panel {
      if panel.positioningRect != box.rect { panel.positioningRect = box.rect }
    } else if let overlay {
      moveMacPopover(next, id, source, box, nil, overlay, nil)
    }
  }
  opening.movePopover = { [weak dialogs, weak host] next in
    guard let host, next.node(source)?.generation == command.sourceGeneration,
      track.refresh(host, source, next)
    else {
      dialogs?.dismissDialog(id, notifyClose: true)
      return
    }
    track.moved?()
  }
  track.watch()
  return true
}
