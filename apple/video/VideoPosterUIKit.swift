extension SessionView {
  func syncPoster(_ view: SceneVideoView, _ id: UInt32, _ fit: UInt32) {
    guard let snapshot else { return }
    let row: ExactSceneImageSource? = snapshot.row(id, .imagesource)
    view.showPoster(
      row == nil ? "" : currentImageSource(snapshot, id),
      kind: row?.kind ?? 0, fit: fit, loader: imageLoader,
      size: snapshot.node(id)?.frame.size ?? .zero)
  }
}
