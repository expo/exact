import AppKit

#if compiler(>=6.4)
  @available(macOS 27.0, *)
  private final class WindowCorners: NSView {
    override var cornerConfiguration: NSViewCornerConfiguration? {
      .corners(radius: .containerConcentric)
    }

    override func viewDidChangeEffectiveCornerRadii() {
      super.viewDidChangeEffectiveCornerRadii()
      superview?.needsLayout = true
    }

    var sent: (CGSize, SIMD4<Float>)?
  }

  @MainActor private func reportWindowCorners(
    _ host: SessionView, _ session: UnsafeMutableRawPointer
  )
    -> Int32
  {
    guard #available(macOS 27.0, *), host.window != nil else { return 0 }
    let probe: WindowCorners
    if let existing = host.subviews.first(where: { $0 is WindowCorners }) as? WindowCorners {
      probe = existing
    } else {
      probe = WindowCorners(frame: host.bounds)
      probe.isHidden = true
      host.addSubview(probe)
    }
    if probe.frame != host.bounds { probe.frame = host.bounds }
    guard let corners = probe.effectiveCornerRadii else { return 0 }
    let size = host.bounds.size
    let r =
      SIMD4(
        Float(corners.topLeft), Float(corners.topRight), Float(corners.bottomRight),
        Float(corners.bottomLeft)) / Float(host.pageZoom.factor)
    if let sent = probe.sent, sent == (size, r) { return 0 }
    let result = exact_session_window_corners(
      session, 0, 0, Float(size.width), Float(size.height), r.x, r.y, r.z, r.w)
    if result >= 0 { probe.sent = (size, r) }
    return result
  }
#endif
