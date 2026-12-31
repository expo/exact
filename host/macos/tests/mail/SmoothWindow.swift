extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing offscreen window or wrong engine owner")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func wait(_ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while true {
        window.layoutIfNeeded()
        if ready() { return }
        precondition(Date() < deadline, "scroll position did not arrive")
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    wait { id("pane") != nil && id("down") != nil }
    let pane = host.views[id("pane")!] as! SceneScrollView
    let actions = host.views[id("actions")!] as! SceneScrollView
    let clip = pane.contentView
    precondition(clip.scrollPosition == CGPoint(x: 30, y: 50))
    clip.scrollToPosition(CGPoint(x: 120, y: 160))
    host.flushMacScrollReports()
    let gestures = host.pointerRoot.gestureRecognizers.count
    pane.isLiveScrolling = true
    precondition(host.performAccessiblePress(id("down")!))
    wait { host.deferredWrites[pane] != nil }
    pane.isLiveScrolling = false
    let reduce = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    precondition(reduce || pane.lineWheel != nil, "deferred write jumped")
    pane.lineWheel?.advance(to: CACurrentMediaTime() + 0.04)
    var intermediate = false
    wait {
      let point = clip.scrollPosition
      precondition(point.x == 120)
      if point.y > 160 && point.y < 430 { intermediate = true }
      return point.y == 430 && pane.lineWheel == nil && actions.lineWheel == nil
        && actions.contentView.scrollPosition.x == 64
    }
    movePosition(pane, clip.scrollRange.origin, true)
    pane.lineWheel?.advance(to: CACurrentMediaTime() + 0.04)
    if !reduce {
      precondition(host.scrollReports.pending[pane.nodeId]?.completed == false)
    }
    pane.lineWheel?.advance(to: .infinity)
    precondition(host.scrollReports.pending[pane.nodeId]?.completed == true)
    precondition(host.pointerRoot.gestureRecognizers.count > gestures, "missing swipe dismissal")
    movePosition(pane, CGPoint(x: clip.scrollRange.minX, y: clip.scrollRange.minY + 430), true)
    pane.isHidden = true
    precondition(clip.scrollPosition.y == 430 && pane.lineWheel == nil)
    precondition(intermediate || reduce)

    let origin = clip.scrollRange.origin
    let target = CGPoint(x: origin.x, y: origin.y + 430)
    movePosition(pane, origin, true)
    precondition(clip.scrollPosition == .zero && pane.lineWheel == nil, "hidden write animated")
    pane.isHidden = false
    movePosition(pane, target, true, reduceMotion: true)
    precondition(clip.scrollPosition.y == 430 && pane.lineWheel == nil, "Reduce Motion ignored")

    // Pixel rounding reaches the requested left offset just before the curve ends.
    pane.moveClip(to: origin)
    let motion = MacLineWheel(pane)
    pane.lineWheel = motion
    let duration = motion.aim(at: CGPoint(x: 30, y: 0), now: 1)
    motion.advance(to: 1 + duration - 0.0001)
    precondition(clip.scrollPosition.x == 30 && pane.movedGeneration != nil)
    ScrollPositionWrites.move(pane, 1, smooth: true)
    precondition(
      pane.lineWheel == nil && host.scrollReports.pending[pane.nodeId]?.completed == true)

    movePosition(pane, origin, true, reduceMotion: false)
    precondition(pane.lineWheel != nil)
    pane.removeFromSuperview()
    precondition(pane.lineWheel == nil, "detached view kept animating")
  }
}
