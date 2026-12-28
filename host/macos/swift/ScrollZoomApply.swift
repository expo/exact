import AppKit

private func zoomSource(_: some NSView) -> String? { nil }
private func zoomDoubleTap<T>(_: T, _: UInt32) -> Bool { true }

@MainActor func rememberPhotoZoom(_ host: SessionView, _ frames: [UInt32]) {
  for id in frames {
    guard let view = host.views[id],
      let scroll = (view as? SceneScrollView) ?? (view.enclosingScrollView as? SceneScrollView),
      scroll.magnification > 1,
      let tap = scroll.gestureRecognizers.first(where: { $0 is PhotoClick }) as? PhotoClick,
      let child = tap.child
    else { continue }
    let size = zoomSize(child)
    guard size.width > 0, size.height > 0 else { continue }
    let clip = scroll.contentView.bounds
    tap.focus = CGPoint(
      x: (clip.midX - child.frame.midX) / size.width,
      y: (clip.midY - child.frame.midY) / size.height)
  }
}

@MainActor func applyScrollZoom(
  _ host: SessionView, _ revision: Revision, _ scene: Snapshot, _ changed: Set<UInt32>
) {
  for id in zoomChanges(revision, scene, changed) {
    guard let scroll = host.views[id] as? SceneScrollView else { continue }
    let key = scene.firstChild(id, only: true)
    let child = key.flatMap { host.views[$0] }
    setPhotoZoom(
      scroll, child, limit: zoomLimit(scene, id), source: child.flatMap { zoomSource($0) },
      generation: key.flatMap { scene.node($0)?.generation } ?? 0, taps: zoomDoubleTap(scene, id),
      layout: key.flatMap { scene.node($0)?.frame } ?? .zero, extent: scene.scrollExtent(id))
  }
}

extension SceneScrollView {
  override func smartMagnify(with event: NSEvent) {
    guard let tap = gestureRecognizers.first(where: { $0 is PhotoClick }) as? PhotoClick else {
      return super.smartMagnify(with: event)
    }
    if tap.gestureRecognizer(tap, shouldAttemptToRecognizeWith: event) {
      tap.toggle(
        at: contentView.convert(event.locationInWindow, from: nil),
        animate: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
    }
  }
}
