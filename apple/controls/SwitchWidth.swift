import Foundation

/// Warns in development when a switch is wider than its layout box.
struct SwitchWidthWarning {
  #if DEVELOPMENT
    private var last: (UInt32?, CGFloat, CGFloat)?
  #endif

  /// `node` tells a recycled switch from the row that held it before.
  mutating func check(_ node: UInt32?, allocated: CGFloat, native: CGFloat) {
    #if DEVELOPMENT
      // Pixel snapping can take a fraction of a point from a box that fits.
      guard allocated > 0, native - allocated > 0.5 else { return }
      if let last, last == (node, allocated, native) { return }
      last = (node, allocated, native)
      let message =
        "Exact warning: switch has \(allocated) pt but needs \(native) pt of width. "
        + "Remove the explicit size to use the native switch size.\n"
      FileHandle.standardError.write(Data(message.utf8))
    #endif
  }
}
