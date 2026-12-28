import AppKit

MainActor.assumeIsolated {
  _ = NSApplication.shared
  let frame = CGRect(x: 0, y: 0, width: 300, height: 200)
  let window = NSWindow(
    contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
  let scroll = NSScrollView(frame: frame)
  window.contentView!.addSubview(scroll)
  let doc = PhotoDocument(frame: frame)
  let photo = NSView(frame: frame)
  doc.addSubview(photo)
  scroll.documentView = doc
  let clip = scroll.contentView
  clip.postsBoundsChangedNotifications = true
  @MainActor func present(_ source: String, limit: CGFloat = 4, taps: Bool = true) {
    setPhotoZoom(scroll, photo, limit: limit, source: source, generation: 1, taps: taps)
    scroll.layoutSubtreeIfNeeded()
  }
  present("a")
  precondition(
    scroll.allowsMagnification && scroll.minMagnification == 1 && scroll.maxMagnification == 4)
  let corner = CGPoint(x: 30, y: 20)
  let tap = scroll.gestureRecognizers.compactMap { $0 as? PhotoClick }.first!
  tap.toggle(at: corner, animate: false)
  precondition(scroll.magnification == 2 && clip.bounds.origin == CGPoint(x: 15, y: 10))
  precondition(tap.pan.isEnabled)
  tap.pan.setTranslation(CGPoint(x: -20, y: -15), in: clip)
  tap.movePhoto()
  precondition(clip.bounds.origin == CGPoint(x: 35, y: 25))
  tap.toggle(at: corner, animate: false)
  precondition(scroll.magnification == 1 && !tap.pan.isEnabled)
  scroll.setMagnification(2.2, centeredAt: corner)
  present("a")
  precondition(abs(photo.convert(photo.bounds, to: scroll).width - 660) < 0.01)
  present("a", limit: 1.5, taps: false)
  precondition(scroll.magnification == 1.5 && !tap.isEnabled)
  tap.toggle(at: corner, animate: false)
  precondition(scroll.magnification == 1.5)
  present("b")
  precondition(scroll.magnification == 1 && clip.bounds.origin == .zero && tap.isEnabled)
  photo.frame.size = CGSize(width: 120, height: 80)
  present("b")
  precondition(photo.frame.origin == CGPoint(x: 90, y: 60))
  scroll.magnification = 2
  precondition(photo.frame.origin == CGPoint(x: 15, y: 10))
  scroll.magnification = 4
  precondition(photo.frame.origin == .zero && doc.frame.size == photo.frame.size)
}

final class PhotoDocument: NSView {
  override var isFlipped: Bool { true }
}
