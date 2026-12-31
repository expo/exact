@MainActor func movePosition(
  _ scroll: SceneScrollView, _ point: CGPoint, _ smooth: Bool,
  reduceMotion: @autoclosure () -> Bool = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
) {
  guard smooth, !scroll.isHiddenOrHasHiddenAncestor, !reduceMotion() else {
    return scroll.moveClip(to: point)
  }
  let range = scroll.contentView.scrollRange
  let motion = MacLineWheel(scroll)
  scroll.lineWheel = motion
  motion.write(CGPoint(x: point.x - range.minX, y: point.y - range.minY))
}

extension MacLineWheel {
  fileprivate func write(_ position: CGPoint) {
    guard let view else { return }
    let duration = aim(at: position, now: CACurrentMediaTime())
    guard duration > 0 else { return advance(to: .infinity) }
    if view.window?.occlusionState.contains(.visible) == true {
      let display = view.displayLink(target: self, selector: #selector(frame))
      display.add(to: .main, forMode: .common)
      link = display
      // Covering the window can suspend the link before its last frame.
      DispatchQueue.main.asyncAfter(deadline: .now() + duration) { [weak self] in
        self?.advance(to: .infinity)
      }
      return
    }
    // An offscreen window receives no display frames. Its scroll reports still have to settle.
    let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] timer in
      MainActor.assumeIsolated {
        guard let self, self.view?.lineWheel === self else { return timer.invalidate() }
        self.advance(to: CACurrentMediaTime())
      }
    }
    RunLoop.main.add(timer, forMode: .common)
  }
}
