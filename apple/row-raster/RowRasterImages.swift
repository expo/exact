import UIKit

extension SessionView {
  private func rowImageHeader(
    _ id: UInt32, _ generation: UInt32, _ kind: UInt32, _ source: String
  ) -> ExactSceneHeader? {
    guard let snapshot, snapshot.node(id)?.generation == generation,
      currentImageSource(snapshot, id) == source,
      let row: ExactSceneImageSource = snapshot.row(id, .imagesource), row.kind == kind
    else { return nil }
    return snapshot.header
  }

  func reportImageFailure(id: UInt32, generation: UInt32, kind: UInt32, source: String) {
    guard rowImageHeader(id, generation, kind, source) != nil else { return }
    notifyImageFailedHook(self, id, generation, kind, source, nil)
  }

  func reportNaturalImageSize(
    id: UInt32, generation: UInt32, kind: UInt32, source: String, size: CGSize?
  ) {
    guard let header = rowImageHeader(id, generation, kind, source) else { return }
    let r = ExactSceneNaturalImageSize(
      session: header.session, revision: header.revision, node: id, generation: generation,
      width: Float(size?.width ?? 0), height: Float(size?.height ?? 0), source_offset: 0,
      source_count: 0)
    pendingImageSizes[id] = (r, source)
    if !imageSizePosted {
      imageSizePosted = true
      DispatchQueue.main.async { [weak self] in self?.reportImageSizes() }
    }
    syncImageLoadSourceHook(self, id, generation, kind, source)
    if let size, size.width > 0, size.height > 0 {
      notifyImageLoadedHook(self, id, generation, kind, source, nil)
    }
  }
}
