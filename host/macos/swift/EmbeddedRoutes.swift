import AppKit
import ObjectiveC

// Only sessions participating in an embedding have associated storage.
@MainActor private final class EmbeddedRoutes {
  private static let token = NSObject()
  private static let key = UnsafeRawPointer(Unmanaged.passUnretained(token).toOpaque())
  weak var parent: SessionView?
  weak var context: ExactModuleContext?
  var epoch: UInt64 = 0
  var children: [ObjectIdentifier: SessionView] = [:]

  static func attached(_ view: SessionView) -> EmbeddedRoutes? {
    objc_getAssociatedObject(view, key) as? EmbeddedRoutes
  }

  init(_ view: SessionView) {
    objc_setAssociatedObject(view, Self.key, self, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  func remove(_ id: ObjectIdentifier) {
    guard let child = children.removeValue(forKey: id) else { return }
    child.removeFromSuperview()
    child.retireWindow()
  }
}

@MainActor func checkEmbeddedRoutes(_ view: SessionView, epoch: UInt64) -> Bool {
  guard let routes = EmbeddedRoutes.attached(view) else { return true }
  if let parent = routes.parent {
    return checkEmbeddedRoutes(parent, epoch: epoch) && !view.retired
  }
  for (id, child) in routes.children {
    if view.retired || child.superview == nil || EmbeddedRoutes.attached(child)?.epoch != epoch {
      routes.remove(id)
    }
  }
  return !view.retired
}

extension SessionView: ExactRouteHost {
  func unmountRoutes(for context: ExactModuleContext) {
    guard let routes = EmbeddedRoutes.attached(self) else { return }
    for (id, child) in routes.children where EmbeddedRoutes.attached(child)?.context === context {
      routes.remove(id)
    }
  }

  func mountRoute(_ path: String?, in container: NSView, for context: ExactModuleContext) throws {
    guard !retired, let appHandle, let app = NSApp.delegate as? ExactMacAppDelegate,
      let registry = app.windowRegistryStorage as? MacWindowRegistry,
      EmbeddedRoutes.attached(self)?.parent == nil, container !== self,
      !(container is SessionView), !isDescendant(of: container)
    else { throw CocoaError(.featureUnsupported) }

    let epoch = exact_app_auth_epoch(appHandle)
    _ = checkEmbeddedRoutes(self, epoch: epoch)
    let routes = EmbeddedRoutes.attached(self) ?? EmbeddedRoutes(self)
    let id = ObjectIdentifier(container)
    if let child = routes.children[id], EmbeddedRoutes.attached(child)?.context !== context {
      throw CocoaError(.featureUnsupported)
    }
    guard let path else {
      routes.remove(id)
      return
    }

    // With no candidate windows the router only validates the destination.
    // The rooted session applies the same guards as an auxiliary window.
    var recipient: UInt64 = 0
    let bytes = Array(path.utf8)
    guard path.hasPrefix("/"), !path.hasPrefix("//"),
      bytes.withUnsafeBufferPointer({
        exact_app_protocol_window(appHandle, $0.baseAddress, $0.count, nil, 0, &recipient)
      }), epoch == exact_app_auth_epoch(appHandle)
    else { throw CocoaError(.fileReadInvalidFileName) }

    if let child = routes.children[id] {
      guard let session = child.session else { throw CocoaError(.userCancelled) }
      if stringBytes({ exact_session_url(session, $0) }) == path { return }
      guard
        bytes.withUnsafeBufferPointer({
          exact_session_open(session, $0.baseAddress, $0.count)
        })
      else { throw CocoaError(.userCancelled) }
      child.take()
      return
    }
    guard container.subviews.isEmpty else { throw CocoaError(.featureUnsupported) }
    let child = SessionView(
      planData: app.planData, startURL: path, frame: container.bounds,
      appHandle: appHandle, sessionId: registry.allocateSessionId(), isPrimary: false, rooted: true)
    let mount = EmbeddedRoutes(child)
    mount.parent = self
    mount.context = context
    mount.epoch = epoch
    routes.children[id] = child
    child.autoresizingMask = [.width, .height]
    container.addSubview(child)
    child.bootIfNeeded()
    guard child.session != nil, !child.retired, epoch == exact_app_auth_epoch(appHandle) else {
      routes.remove(id)
      throw CocoaError(.userCancelled)
    }
  }
}
