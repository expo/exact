extension WindowSource { func followDisplay() {} }

@MainActor func reportWindowInsets(
  _ raw: UnsafeMutableRawPointer, _ width: Float, _ height: Float, _ font: Float,
  _ insets: ExactSafeAreaInsets, _ hasContent: Bool, _ content: ExactSafeAreaInsets,
  _ hasScreen: Bool, _ screen: ExactSafeAreaInsets, _ frames: UnsafePointer<ExactWindowFrames>?,
  _ hasScheme: Bool, _ dark: Bool, _ hasReader: Bool, _ reader: Bool,
  _ fullscreen: Bool, _ display: UInt32
) -> Int32 {
  let host = Unmanaged<SessionView>.fromOpaque(raw).takeUnretainedValue()
  precondition(host.openings == 0)
  if #available(macOS 26, *) {
    precondition(display == 1 << 28)
  } else {
    precondition(display == 0)
  }
  return exact_session_resize_with_insets(raw, width, height, font, insets)
}

MainActor.assumeIsolated {
  _ = NSApplication.shared
  let frame = NSMakeRect(0, 0, 400, 300)
  let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: true)
  let host = SessionView(frame: frame)
  window.contentView = host
  host.ready = true
  host.needsLayout = true
  host.layoutSubtreeIfNeeded()
  precondition(host.openings == 1)
  if #available(macOS 26, *) {
    precondition(host.samples.count == 1, "window opened without glass availability")
  } else {
    precondition(host.samples.count <= 1 && withGlassAvailability(UInt32(0)) == 0)
  }
}
