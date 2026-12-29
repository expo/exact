@MainActor func timelinePort(_ session: SessionView, _ id: UInt32, _ horizontal: Bool)
  -> (border: CGFloat, leading: CGFloat, trailing: CGFloat)?
{
  guard let scroll = session.views[id] as? SceneScrollView else { return nil }
  let credit = scroll.documentCredit
  return (0, horizontal ? credit.left : credit.top, horizontal ? credit.right : credit.bottom)
}

// AppKit changes clip bounds on the frame that moves the document, including
// momentum and animated reveals. Seek before scroll reports can be coalesced.
@MainActor func sampleMacScrollTimeline(_ view: NSView?) {
  guard let scroll = view as? SceneScrollView, let host = scroll.host else { return }
  let id = scroll.nodeId
  let timelines = host.fades.timelines
  guard let consumers = timelines.targets[id], host.views[id] === scroll else { return }
  let clip = scroll.contentView
  let inset = clip.contentInsets
  var visible = clip.bounds
  visible.origin = clip.scrollPosition
  visible.size.width -= inset.left + inset.right
  visible.size.height -= inset.top + inset.bottom
  let content = clip.documentRect.size
  let source = timelines.rows[id]?.timeline
  let named = ScrollProgress(visible, content, source, scrollsLeft(host, id))
  for target in consumers {
    guard let row = timelines.rows[target.node] else { continue }
    let progress: Double?
    if let view = target.view {
      progress = view.progress(visible, content, row.timeline)
    } else {
      guard source?.drag != true else { continue }
      progress = named.progress(row.timeline)
    }
    host.fades.seek(target.node, progress)
  }
}
