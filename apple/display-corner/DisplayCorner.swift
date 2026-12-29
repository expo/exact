import UIKit

@available(iOS 26.0, *)
private final class DisplayCorner: UIView {
  let readers = NSHashTable<SessionView>.weakObjects()
  private(set) var radius: CGFloat?

  override func layoutSubviews() {
    super.layoutSubviews()
    let corners: [UIRectCorner] = [.topLeft, .topRight, .bottomLeft, .bottomRight]
    let next = corners.map { effectiveRadius(corner: $0) }.max()
    guard next != radius else { return }
    radius = next
    for host in readers.allObjects {
      if host.window === window {
        host.scheduleViewportUpdate()
      } else {
        readers.remove(host)
      }
    }
  }
}

@MainActor func reportDisplayCorner(_ host: SessionView, _ session: UnsafeMutableRawPointer)
  -> Int32
{
  guard #available(iOS 26.0, *), let window = host.window else { return 0 }
  let probe: DisplayCorner
  if let existing = window.subviews.first(where: { $0 is DisplayCorner }) as? DisplayCorner {
    probe = existing
  } else {
    probe = DisplayCorner(frame: window.bounds)
    probe.isHidden = true
    probe.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    probe.cornerConfiguration = .corners(radius: .containerConcentric())
    window.addSubview(probe)
    probe.setNeedsLayout()
  }
  probe.layoutIfNeeded()
  probe.readers.add(host)
  guard let radius = probe.radius else { return 0 }
  return exact_session_display_corner(session, Float(radius))
}
