import ExactAppModules
import ExactModules
import Foundation
import PhotosUI

/// A temporary URL gives image and video views the bytes the person chose.
final class ExactPhotosModule: ExactModule {
  private let directory = FileManager.default.temporaryDirectory.appendingPathComponent(
    UUID().uuidString)
  private var photos: ExactPhotosSession?

  func pickMedia(context call: CallContext, args: ExactPhotos_PickMediaArgs) async throws
    -> [PhotoAsset]
  {
    let batch = directory.appendingPathComponent(UUID().uuidString)
    let session = ExactPhotosSession(
      sessionId: call.sessionId, generation: call.generation, tempBaseDir: batch)
    photos = session
    let root = "app:/tmp/\(directory.lastPathComponent)/\(batch.lastPathComponent)"
    return try await context.present(call) { presenter, reply in
      let picker = try session.makePickerViewController(context: call) { result in
        Task { @MainActor in
          switch result {
          case .success(let items):
            reply.send(
              items.map { item in
                let file = item.stagedFileUrl
                let folder = file.deletingLastPathComponent().lastPathComponent
                return PhotoAsset(
                  id: "\(root)/\(folder)/\(file.lastPathComponent)",
                  kind: item.kind == "video" ? .video : .image)
              })
          case .failure(let error):
            reply.fail(error)
          }
        }
      }
      var ended = false
      presenter.present(picker, animated: true) { [weak picker] in
        if ended { picker?.dismiss(animated: false) }
      }
      return {
        ended = true
        session.cancelPendingPick(requestId: call.requestId)
      }
    }
  }

  override func destroy() {
    photos?.destroy()
    try? FileManager.default.removeItem(at: directory)
  }
}
