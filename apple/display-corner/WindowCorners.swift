import UIKit

// Measure the four corners where the page sits. A session can occupy only
// part of the window, and the window can change shape without a resize.
@available(iOS 26.0, *)
private final class WindowCorners: UIView {
  private var radii: SIMD4<Float>?
  private var sampling = false

  func sample() -> SIMD4<Float>? {
    sampling = true
    layoutIfNeeded()
    sampling = false
    return radii
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    func radius(_ corner: UIRectCorner) -> Float { Float(effectiveRadius(corner: corner)) }
    let next = SIMD4(radius(.topLeft), radius(.topRight), radius(.bottomRight), radius(.bottomLeft))
    if radii != next {
      if !sampling, radii != nil { (superview as? SessionView)?.scheduleViewportUpdate() }
      radii = next
    }
  }
}

@MainActor func reportWindowCorners(_ host: SessionView, _ session: UnsafeMutableRawPointer)
  -> Int32
{
  guard #available(iOS 26.0, *), host.window != nil, !host.bounds.isEmpty else { return 0 }
  let probe: WindowCorners
  if let existing = host.subviews.first(where: { $0 is WindowCorners }) as? WindowCorners {
    probe = existing
  } else {
    probe = WindowCorners(frame: host.bounds)
    probe.isHidden = true
    probe.cornerConfiguration = .corners(radius: .containerConcentric())
    probe.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    host.addSubview(probe)
    probe.setNeedsLayout()
  }
  guard let r = probe.sample() else { return 0 }
  let frame = host.bounds
  let origin = host.contentRect.origin
  return exact_session_window_corners(
    session, Float(frame.minX - origin.x), Float(frame.minY - origin.y), Float(frame.width),
    Float(frame.height), r.x, r.y, r.z, r.w)
}
