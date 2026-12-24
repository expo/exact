import UIKit

extension SessionView {
  var geometryObservers: GeometryObservers {
    let key = UnsafeRawPointer(
      Unmanaged.passUnretained(GeometryObservers.self as AnyObject).toOpaque())
    if let observers = objc_getAssociatedObject(self, key) as? GeometryObservers {
      return observers
    }
    let observers = GeometryObservers()
    objc_setAssociatedObject(self, key, observers, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return observers
  }
}

struct PendingIntersections {
  let revision: Revision
  @MainActor func apply(_ host: SessionView, _ accepted: Bool) {
    host.geometryObservers.applied(host, revision, accepted)
  }
}

func pendingIntersections(_: SessionView, _ revision: Revision) -> PendingIntersections {
  PendingIntersections(revision: revision)
}

@MainActor func moveIntersections(_ host: SessionView, _ id: UInt32?) {
  host.geometryObservers.moved(host, id)
}

@MainActor func postAppNativeEvent(
  _ session: UnsafeMutableRawPointer, _ target: ExactSceneTarget, _ kind: UInt32,
  _ value: String, _ scene: Snapshot
) -> Bool {
  guard let authority = scene.authority else { return false }
  var target = target
  var queued = false
  let accepted = Array(value.utf8).withUnsafeBufferPointer {
    exact_session_native(
      session, &target, authority.raw, kind, 0, $0.baseAddress, $0.count, &queued)
  }
  var ran = false
  return accepted && (!queued || exact_session_run_shown(session, &ran))
}
