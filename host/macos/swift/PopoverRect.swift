typealias MacSourceRect = CGRect

func macSourceRect(_ p: UnsafePointer<Double>?) -> CGRect? {
  p.map { CGRect(x: $0[0], y: $0[1], width: $0[2], height: $0[3]) }
}

/// Several open panels can share a scroller. Restore its flags after the last observer leaves.
private final class MacRectNotifications {
  private let frame, bounds: Bool
  private var count = 0

  private init(_ view: NSView) {
    frame = view.postsFrameChangedNotifications
    bounds = view.postsBoundsChangedNotifications
    view.postsFrameChangedNotifications = true
    view.postsBoundsChangedNotifications = true
  }

  static func enable(_ view: NSView) -> (() -> Void)? {
    let key = unsafeBitCast(Self.self, to: UnsafeRawPointer.self)
    let current = objc_getAssociatedObject(view, key) as? MacRectNotifications
    guard
      current != nil || !view.postsFrameChangedNotifications
        || !view.postsBoundsChangedNotifications
    else { return nil }
    let flags = current ?? MacRectNotifications(view)
    if current == nil { objc_setAssociatedObject(view, key, flags, .OBJC_ASSOCIATION_RETAIN) }
    flags.count += 1
    return { [weak view] in
      flags.count -= 1
      guard let view, flags.count == 0 else { return }
      objc_setAssociatedObject(view, key, nil, .OBJC_ASSOCIATION_RETAIN)
      view.postsFrameChangedNotifications = flags.frame
      view.postsBoundsChangedNotifications = flags.bounds
    }
  }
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
    super.init()
    guard refresh(host, id, snapshot) else { return nil }
  }

  func refresh(_ host: SessionView, _ id: UInt32, _ snapshot: Snapshot) -> Bool {
    guard let node = snapshot.node(id), !snapshot.inert(id) else { return false }
    let holder: NSView
    if let view = host.views[id] {
      holder = view
      layoutFrame = nil
    } else {
      guard snapshot.tier(node) == .nothing else { return false }
      let place = host.placement(id, in: snapshot)
      holder = place.parent
      layoutFrame = place.frame
    }
    guard holder.window != nil else { return false }
    if holder !== source {
      stop()
      source = holder
      if moved != nil { watch() }
    }
    return true
  }

  func watch() {
    guard let source else { return }
    for view in sequence(first: source, next: \.superview) {
      if let reset = MacRectNotifications.enable(view) { restore.append(reset) }
      for event in [NSView.boundsDidChangeNotification, NSView.frameDidChangeNotification] {
        NotificationCenter.default.addObserver(
          self, selector: #selector(move), name: event, object: view)
      }
    }
  }

  deinit { stop() }

  private func stop() {
    NotificationCenter.default.removeObserver(self)
    for reset in restore { reset() }
    restore.removeAll()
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
  guard let track = MacRectAnchor(host, source, snapshot, rect),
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
  var edge = macPopoverEdge(snapshot, id, source, anchor.view)
  weak var surface = anchor.view
  if open {
    dialogs.retargetPopover(command)
    moveMacPopover(snapshot, id, source, anchor, edge, overlay, panel)
  }
  track.moved = { [weak host, weak track, weak panel, weak overlay] in
    guard let next = host?.snapshot, let box = track?.visible() else { return }
    let preferred = macPopoverEdge(next, id, source, box.view)
    if overlay != nil || preferred != edge || surface !== box.view {
      (surface, edge) = (box.view, preferred)
      moveMacPopover(next, id, source, box, preferred, overlay, panel)
    } else if let panel, panel.positioningRect != box.rect {
      panel.positioningRect = box.rect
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
