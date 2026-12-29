@MainActor struct MacScrollTargets {
  private var observing = false
  var targets: [UInt32: [(node: UInt32, view: ViewTimeline?)]] = [:]

  mutating func reset() { targets.removeAll(keepingCapacity: true) }
  mutating func remove(_ id: UInt32) { targets[id] = nil }
  mutating func bind(_ id: UInt32, _ source: UInt32, _ view: ViewTimeline?, _ host: SessionView)
    -> Bool
  {
    guard host.views[source] is SceneScrollView else { return false }
    if !observing {
      NSWorkspace.shared.notificationCenter.addObserver(
        host, selector: #selector(SessionView.timelineMotionChanged),
        name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
      observing = true
    }
    targets[source, default: []].append((id, view))
    return true
  }

  func sample(_ host: SessionView) {
    for source in targets.keys { sampleMacScrollTimeline(host.views[source]) }
  }
}

extension SessionView {
  @objc fileprivate func timelineMotionChanged() {
    guard !retired, let snapshot else { return }
    let consumers = fades.timelines.scrolls.targets.values.flatMap { $0.map(\.node) }
    if !consumers.isEmpty { fades.apply(self, snapshot, consumers) }
  }
}

// A toolbar can take space already paid for by padding without moving the clip.
@MainActor func macTimelineCreditChange(_ scroll: SceneScrollView, _ credit: NSEdgeInsets)
  -> (() -> Void)?
{
  guard macViewTimelines, !NSEdgeInsetsEqual(credit, scroll.documentCredit), let host = scroll.host,
    let scene = host.snapshot,
    host.fades.timelines.scrolls.targets[scroll.nodeId]?.contains(where: { $0.view != nil }) == true
  else { return nil }
  return { host.fades.timelines.sync(host, scene) }
}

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
  guard let consumers = timelines.scrolls.targets[id], host.views[id] === scroll else { return }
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
      progress = named.progress(row.timeline)
    }
    host.fades.seek(target.node, progress)
  }
}
