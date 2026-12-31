import AppKit

// The uniform renderer draws an image from its picture, which is loaded for the element. The element
// gets a view only for what asks for one, as a text does (LLP 1172.023.008 D10).

/// The tables that say which picture an image has, how it looks and what it is called.
private let plainTables: UInt64 = [
  SceneTable.node, .site, .paint, .borderpattern, .lineargradient, .label, .authored, .imagesource,
  .imagestyle,
].reduce(0) { $0 | macTableBit($1) }

/// Whether the renderer draws an image in a scroller and nothing has asked for its view. The caption of a
/// native control has its own picture and no view. A status item and a picture to share take theirs from
/// the view.
@MainActor func macDrawsImageAlone(
  _ host: SessionView, _ scene: Snapshot, _ node: ExactSceneNode
) -> Bool {
  let id = node.node
  guard isImageSceneKind(node.kind), !host.textMounts.all, !host.textMounts.nodes.contains(id),
    node.flags & ~(SceneFlag.layoutRtl | SceneFlag.authoredInert) == 0,
    exact_snapshot_node_table_mask(scene.raw, id, ~plainTables) == 0,
    uniformIsOpen(host), scene.isInMacColumn(id), !isInMacDialog(scene, id),
    scene.tier(node) != .nothing, let parent = UInt32(exactly: scene.parent(id)),
    exact_snapshot_node_table_mask(scene.raw, parent, macTableBit(.menucommand)) == 0,
    !hasTemplates(scene)
      || !scene.pathUp(id).contains(where: { macTemplateScale(scene, $0) != nil })
  else { return false }
  // AppKit draws symbols, and a cached picture that is gone leaves a hole.
  let source: ExactSceneImageSource? = scene.row(id, .imagesource)
  let style: ExactSceneImageStyle? = scene.row(id, .imagestyle)
  return (source?.kind ?? 0) < 2 && (style?.extend ?? 0) == 0
}

/// The pictures of the images without views.
@MainActor private final class MacPictures {
  private struct Load {
    var mount: ExactSceneNaturalImageSize
    let source: String, kind: UInt32, turn: Int
    var isDone = false, image: MacLoadedImage?, request: (URL, UUID)?

    /// The picture, unless the app may have written its file again.
    var current: MacLoadedImage? {
      source.utf8.starts(with: "app:/".utf8) && image?.file?.isCurrent != true ? nil : image
    }
  }

  private static let key = unsafeBitCast(MacPictures.self, to: UnsafeRawPointer.self)
  private var loads: [UInt32: Load] = [:]
  /// Tells the answer to a load from that to an earlier one of the same element.
  private var turn = 0

  static func held(_ host: SessionView) -> MacPictures? {
    objc_getAssociatedObject(host, key) as? MacPictures
  }

  static func of(_ host: SessionView) -> MacPictures {
    if let pictures = held(host) { return pictures }
    let pictures = MacPictures()
    objc_setAssociatedObject(host, key, pictures, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return pictures
  }

  func load(
    _ host: SessionView, _ mount: ExactSceneNaturalImageSize, _ source: String, _ kind: UInt32
  ) {
    let id = mount.node
    if let load = loads[id], load.kind == kind, load.source.utf8.elementsEqual(source.utf8) {
      let isNew = load.mount.generation != mount.generation
      loads[id]!.mount = mount
      guard isNew, load.isDone else { return }
      // The engine forgets the size of an element that is made again.
      if let image = load.current {
        return macImageLoaded(host, mount, kind, source, nil, image.natural)
      }
    }
    drop(id, host)
    guard !source.isEmpty else { return }
    turn += 1
    let turn = turn
    loads[id] = Load(mount: mount, source: source, kind: kind, turn: turn)
    let done: (Result<MacLoadedImage, Error>) -> Void = { [weak host, weak self] result in
      if let host { self?.loaded(host, id, turn, try? result.get()) }
    }
    let loader = macWindowImages(host).loader
    if kind == 1 {
      loader.loadBundledAsset(source, pixels: ImagePixels.whole, fit: 4, done: done)
    } else if let url = URL(string: source) {
      let ticket = loader.loadRemote(url, pixels: ImagePixels.whole, fit: 4, done: done)
      if let load = loads[id], load.turn == turn, !load.isDone {
        loads[id]!.request = (url, ticket)
      }
    } else {
      loaded(host, id, turn, nil)
    }
  }

  private func loaded(_ host: SessionView, _ id: UInt32, _ turn: Int, _ image: MacLoadedImage?) {
    guard var load = loads[id], load.turn == turn else { return }
    (load.isDone, load.image, load.request) = (true, image, nil)
    loads[id] = load
    if let image { giveMacUniform(host, load.source, image.cgImage) }
    macImageLoaded(host, load.mount, load.kind, load.source, nil, image?.natural)
  }

  /// The picture that an element's new view shows at once.
  func held(_ id: UInt32, _ kind: UInt32, _ source: String) -> MacLoadedImage? {
    guard let load = loads[id], load.kind == kind, load.source.utf8.elementsEqual(source.utf8)
    else { return nil }
    return load.current
  }

  private func drop(_ id: UInt32, _ host: SessionView) {
    guard let (url, ticket) = loads.removeValue(forKey: id)?.request else { return }
    macWindowImages(host).loader.cancel(url, ticket, kind: 0)
  }

  func keep(_ host: SessionView, _ scene: Snapshot) {
    for id in loads.keys where scene.node(id).map({ isImageSceneKind($0.kind) }) != true {
      drop(id, host)
    }
  }
}

/// Loads the picture of an image that has no view.
@MainActor func loadMacPicture(_ host: SessionView, _ scene: Snapshot, _ node: ExactSceneNode) {
  guard macDrawsImageAlone(host, scene, node) else { return }
  let row: ExactSceneImageSource? = scene.row(node.node, .imagesource)
  let source = row == nil ? "" : scene.sideText(node.node, .imagesource)
  let mount = macImageMount(host, scene, node, row?.kind ?? 0, source)
  MacPictures.of(host).load(host, mount, source, row?.kind ?? 0)
}

/// The picture of an element that had no view.
@MainActor func heldMacPicture(
  _ host: SessionView, _ id: UInt32, _ kind: UInt32, _ source: String
) -> MacLoadedImage? { MacPictures.held(host)?.held(id, kind, source) }

/// Forgets the pictures of images that the scene no longer has.
@MainActor func keepMacPictures(_ host: SessionView, _ scene: Snapshot) {
  MacPictures.held(host)?.keep(host, scene)
}
