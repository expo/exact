import UIKit
import UniformTypeIdentifiers

@MainActor final class FileDrop {
  private static let key = NSObject()
  let item = LocalLinkTransfer(type: "Files", data: "x-exact/file")
  let directory = PickedFiles.directory(under: FileManager.default.temporaryDirectory)
  private var parts: [PickedFiles.Part?] = []
  private var pending = 0

  static func transfer(_ session: UIDropSession) -> FileDrop? {
    guard session.localDragSession == nil else { return nil }
    let address = UnsafeRawPointer(Unmanaged.passUnretained(key).toOpaque())
    if let drop = objc_getAssociatedObject(session, address) as? FileDrop { return drop }
    guard !session.items.isEmpty, session.items.allSatisfy({ representation($0) != nil })
    else { return nil }
    let drop = FileDrop()
    objc_setAssociatedObject(session, address, drop, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return drop
  }

  private static func representation(_ item: UIDragItem) -> String? {
    item.itemProvider.registeredTypeIdentifiers.first { identifier in
      guard let type = UTType(identifier) else { return false }
      return type.conforms(to: .data) && !type.conforms(to: .url)
    }
  }

  func load(_ items: [UIDragItem], deliver: @escaping @MainActor (PickedFiles) -> Bool) {
    guard parts.isEmpty else { return }
    pending = items.count
    parts = Array(repeating: nil, count: pending)
    let directory = directory
    // UIKit grants access during performDrop. Each URL lasts only through its callback.
    for (index, drag) in items.enumerated() {
      guard let type = Self.representation(drag) else {
        received(nil, index, deliver)
        continue
      }
      drag.itemProvider.loadFileRepresentation(forTypeIdentifier: type) { url, _ in
        let part = try? url.map {
          try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
          return try PickedFiles.Part($0, at: index, in: directory)
        }
        DispatchQueue.main.async { self.received(part, index, deliver) }
      }
    }
  }

  private func received(
    _ part: PickedFiles.Part?, _ index: Int, _ deliver: (PickedFiles) -> Bool
  ) {
    parts[index] = part
    pending -= 1
    guard pending == 0 else { return }
    let files = parts.compactMap { $0 }
    if files.count == parts.count, deliver(PickedFiles(directory: directory, parts: files)) {
      return
    }
    Task {
      await Task.detached { [directory] in try? FileManager.default.removeItem(at: directory) }
        .value
      item.end()?.finish()
    }
  }
}

@MainActor func fileItem(_ host: SessionView, _ session: UIDropSession) -> LocalLinkTransfer? {
  FileDrop.transfer(session)?.item
}

@MainActor func importFiles(
  _ host: SessionView, _ session: UIDropSession, _ item: LocalLinkTransfer, _ path: DropPath,
  _ scene: Snapshot
) {
  guard let visit = path.receiver, let view = host.views[visit.row.node], let window = view.window
  else { return }
  let header = scene.header
  FileDrop.transfer(session)?.load(session.items) { [weak host, weak view, weak window] files in
    let id = visit.row.node
    guard let host, let view, let window, view.window === window, host.views[id] === view,
      let current = host.snapshot, header.session == current.header.session,
      header.generation == current.header.generation,
      current.acceptsTarget(id, generation: visit.generation),
      let row: ExactSceneDropTarget = current.row(id, .droptarget),
      row.type_end != 0, item.accepted(by: row, in: current)
    else { return false }
    registerPickedFiles(host, files.directory, files.paths)
    if item.commit(path, on: host, scene: current, files: files.payload) { return true }
    forgetPickedFiles(host, files.directory)
    return false
  }
}
