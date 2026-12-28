import ExactAppModules
import ExactModules
import Foundation
import Photos
import UIKit

@main
struct PhotoLibraryProbe {
  @MainActor
  static func main() async throws {
    let checks = Checks()
    let module = ExactPhotosModule(context: ExactModuleContext())
    let host = ExactSDKHost()
    let call = context()
    host.begin(call) { true }
    host.bind(module.context, call, grants: ["photos.library", "fs.read"])
    func query(after: Double? = nil, before: Double? = nil, limit: Int64? = nil) async throws
      -> PhotoLibrary
    {
      try await module.queryLibrary(
        context: call,
        args: ExactPhotos_QueryLibraryArgs(takenAfter: after, takenBefore: before, limit: limit))
    }
    func refusal(_ id: String) async -> String {
      do {
        _ = try await module.openPhoto(context: call, args: ExactPhotos_OpenPhotoArgs(id: id))
        return "opened"
      } catch ModuleCallError.custom(let code, _) {
        return code
      } catch { return "\(error)" }
    }
    // Runs share a device, and each starts in another second.
    let base = Date().timeIntervalSince1970.rounded(.down) * 1000 - 1e12
    if PHPhotoLibrary.authorizationStatus(for: .readWrite) == .denied {
      let refused = try await query(after: base, before: base + 1000)
      checks.that(refused.status == .denied && refused.photos.isEmpty, "a refusal is an answer")
      checks.that(await refusal("missing") == "PermissionDenied", "a refusal opens nothing")
      checks.finish()
    }
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    let canvas = CGRect(x: 0, y: 0, width: 3000, height: 2000)
    let picture = UIGraphicsImageRenderer(size: canvas.size, format: format)
      .jpegData(withCompressionQuality: 0.8) {
        UIColor.red.setFill()
        $0.fill(canvas)
      }
    try await PHPhotoLibrary.shared().performChanges {
      for offset in [100.0, 0, 200] {
        let request = PHAssetCreationRequest.forAsset()
        request.addResource(with: .photo, data: picture, options: nil)
        request.creationDate = Date(timeIntervalSince1970: (base + offset) / 1000)
      }
    }
    let unbounded = try await query()
    checks.that(!unbounded.photos.isEmpty, "a query without date bounds")
    if unbounded.status == .limited {
      checks.that(unbounded.photos.allSatisfy { $0.takenAt == nil }, "missing capture time")
      checks.that(await refusal(unbounded.photos[0].id) == "opened", "open a shared photo")
      host.close()
      checks.finish()
    }
    let all = try await query(after: base, before: base + 1000)
    checks.that(all.status == .granted, "full access")
    let offsets = all.photos.map { (($0.takenAt ?? 0) - base).rounded() }
    checks.that(offsets == [200, 100, 0], "newest first with capture times: \(offsets)")
    let middle = try await query(after: base + 100, before: base + 200)
    checks.that(
      middle.photos == [all.photos[1]], "the first bound is included and the second is not")
    let one = try await query(after: base, before: base + 1000, limit: 1)
    checks.that(one.photos == [all.photos[0]], "the limit keeps the newest")
    let none = try await query(after: base + 300, before: base + 1000)
    checks.that(none.status == .granted && none.photos.isEmpty, "an empty answer has access")

    let opened = try await module.openPhoto(
      context: call, args: ExactPhotos_OpenPhotoArgs(id: all.photos[0].id))
    let file = FileManager.default.temporaryDirectory
      .appendingPathComponent(String(opened.id.dropFirst("app:/tmp/".count)))
    let bytes = try? await module.context.readFile(opened.id, for: call)
    let size = bytes.flatMap { UIImage(data: $0)?.size }
    checks.that(
      opened.id.hasPrefix("app:/tmp/picked/") && opened.path == opened.id && opened.kind == .image
        && size == canvas.size, "a session copy of the chosen photo")
    checks.that(await refusal("missing") == "NotFound", "an unknown photo is not found")

    let folders = { try FileManager.default.contentsOfDirectory(atPath: module.directory.path) }
    let before = try folders()
    let stopped = Task { await refusal(all.photos[1].id) }
    stopped.cancel()
    checks.that(await stopped.value == "\(CancellationError())", "a cancelled call ends")
    checks.that(try folders() == before, "a cancelled call leaves no copy")
    host.close()
    checks.that(
      !FileManager.default.fileExists(atPath: file.deletingLastPathComponent().path),
      "session cleanup")
    checks.finish()
  }
}
