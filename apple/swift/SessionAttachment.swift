import ObjectiveC

/// Each optional host has one slot on its owning session. Keep the association
/// visible during teardown so callbacks see the retiring host.
@MainActor
protocol SessionAttachment: AnyObject {
  init(on view: SessionView)
  func willDetach(from view: SessionView)
}

extension SessionAttachment {
  // Each final host class has a distinct, process-lifetime identity.
  private static func key() -> UnsafeRawPointer {
    UnsafeRawPointer(Unmanaged.passUnretained(Self.self as AnyObject).toOpaque())
  }

  static func attached(to view: SessionView) -> Self? {
    objc_getAssociatedObject(view, key()) as? Self
  }

  @discardableResult
  static func ensure(on view: SessionView) -> Self {
    if let host = attached(to: view) { return host }
    let host = Self(on: view)
    objc_setAssociatedObject(view, key(), host, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return host
  }

  static func detach(from view: SessionView) {
    guard let host = attached(to: view) else { return }
    host.willDetach(from: view)
    objc_setAssociatedObject(view, key(), nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
}
