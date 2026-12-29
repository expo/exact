import AppKit

@MainActor func sampleOrientation(_ window: NSWindow, _ reading: inout SchemeReading) {
  guard let screen = window.screen ?? NSScreen.main else { return }
  let key = NSDeviceDescriptionKey("NSScreenNumber")
  let id = screen.deviceDescription[key] as? CGDirectDisplayID
  let degrees = id.map(CGDisplayRotation) ?? 0
  reading.display |= displayOrientation(screen.frame.size, degrees)
}

// CGDisplayRotation gives clockwise degrees. The frame already has the rotated dimensions.
func displayOrientation(_ size: CGSize, _ degrees: Double) -> UInt32 {
  let turns = UInt32(truncatingIfNeeded: Int((degrees / 90).rounded())) & 3
  let shape: UInt32 = size.width > size.height ? 2 : 0
  let kind = shape | (turns >> 1)
  return (kind | turns << 2) << 21
}
