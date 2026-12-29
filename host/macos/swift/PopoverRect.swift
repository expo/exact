typealias MacSourceRect = CGRect

func macSourceRect(_ p: UnsafePointer<Double>?) -> CGRect? {
  p.map { CGRect(x: $0[0], y: $0[1], width: $0[2], height: $0[3]) }
}

/// Keep the last visible position in the window while a resize hides the source.
private final class MacRectAnchor: NSObject {
  weak var source: NSView?
  let rect: CGRect
  var moved: (() -> Void)?

  init(_ source: NSView, _ rect: CGRect) {
    self.source = source
    self.rect = rect
    super.init()
    for view in sequence(first: source, next: \.superview) {
      for event in [NSView.boundsDidChangeNotification, NSView.frameDidChangeNotification] {
        NotificationCenter.default.addObserver(
          self, selector: #selector(move), name: event, object: view)
      }
    }
  }

  @objc private func move() { moved?() }

  func visible() -> MacPopoverHost.Anchor? {
    guard let source, let surface = source.window?.contentView, !source.isHiddenOrHasHiddenAncestor,
      [rect.origin.x, rect.origin.y, rect.width, rect.height].allSatisfy(\.isFinite),
      rect.size.width > 0, rect.size.height > 0
    else { return nil }
    let bounds = source.bounds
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
  guard let view = host.views[source], !snapshot.inert(source) else { return true }
  let track = MacRectAnchor(view, rect)
  guard let anchor = track.visible() else {
    NSLog(
      "Exact refused sourceRect. Give a finite rectangle with positive size visible in the source.")
    return true
  }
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
    guard next.node(source)?.generation == command.sourceGeneration, let view = track.source,
      host?.views[source] === view, view.window != nil
    else {
      dialogs?.dismissDialog(id, notifyClose: true)
      return
    }
    track.moved?()
  }
  return true
}
