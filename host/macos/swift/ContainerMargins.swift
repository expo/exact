import AppKit

@inline(__always) private func needsMarginSample(_: SessionView) -> Bool { true }

// AppKit adds these distances inside the safe rectangle of each view.
// Measure without a window so the pane can supply its own safe area.
private let macMargins = MainActor.assumeIsolated {
  let view = NSView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
  let guide = view.layoutMarginsGuide
  view.layoutSubtreeIfNeeded()
  return (Float(guide.frame.minX), Float(view.bounds.maxX - guide.frame.maxX))
}

@_cdecl("exact_mac_container_margins")
func macContainerMargins(_ left: UnsafeMutablePointer<Float>, _ right: UnsafeMutablePointer<Float>)
{
  (left.pointee, right.pointee) = macMargins
}
