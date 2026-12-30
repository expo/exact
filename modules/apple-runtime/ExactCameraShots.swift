import CoreGraphics
import ExactModules
import Foundation
import ObjectiveC

@_spi(Camera) @MainActor public protocol ExactShotSource: AnyObject {
  func shot(_ id: String) async throws -> CGImage?
}

extension ExactModuleContext {
  private static let shotKey = NSObject()

  // A view can keep showing a shot while another view owns the camera.
  private func sources(_ host: ExactSDKHost) -> NSHashTable<AnyObject> {
    let key = UnsafeRawPointer(Unmanaged.passUnretained(Self.shotKey).toOpaque())
    if let views = objc_getAssociatedObject(host, key) as? NSHashTable<AnyObject> { return views }
    let views = NSHashTable<AnyObject>.weakObjects()
    objc_setAssociatedObject(host, key, views, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return views
  }

  @_spi(Camera) public func registerShot(_ view: any ExactShotSource, for call: CallContext) throws
  {
    sources(try sdk(call, grant: "media.camera")).add(view)
  }

  @_spi(Camera) public func shot(_ id: String, for call: CallContext) async throws -> CGImage? {
    for case let view as any ExactShotSource in sources(try sdk(call)).allObjects {
      if let image = try await view.shot(id) { return image }
    }
    return nil
  }
}
