import UIKit

final class OpenPresentation {
  enum End {
    case presented
    case refused(String)
  }
  private(set) var end: End?
  var attempts = 0
  func finish(_ result: End) {
    if end == nil { end = result }
  }
}

extension SessionView {
  func takeOpening(_ attempt: OpenPresentation) {
    guard acknowledgement == nil, !unappliedFrame else {
      return attempt.finish(.refused("present the previous frame before opening a URL"))
    }
    let earlierError = sessionError()
    if !earlierError.isEmpty { refuse(earlierError) }
    nextOpenFrame = attempt
    take()
  }

  func finishEmptyOpening(_ opening: OpenPresentation?, error: String) -> Bool {
    guard let opening else { return true }
    #if CANVAS && IMAGES
      if error.isEmpty, let session, exact_canvas_waiting_on_mount(session) {
        nextOpenFrame = opening
        exerciseDeferredCanvasOpen()
        return false
      }
    #endif
    opening.finish(error.isEmpty ? .presented : .refused(error))
    return true
  }
}
