import Foundation

struct SwitchWidthWarning {
  #if DEVELOPMENT
    private var last: (CGFloat, CGFloat)?
  #endif

  mutating func check(_ allocated: CGFloat, native: CGFloat) {
    #if DEVELOPMENT
      guard allocated > 0, allocated < native else {
        last = nil
        return
      }
      if let last, last == (allocated, native) { return }
      last = (allocated, native)
      let message =
        "Exact warning: switch has \(allocated) pt but needs \(native) pt of width. "
        + "Remove the explicit size to use the native switch size.\n"
      FileHandle.standardError.write(Data(message.utf8))
    #endif
  }
}
