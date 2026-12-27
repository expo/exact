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
    let previous = objc_getAssociatedObject(session, address) as? FileDrop
    // UIKit ends the interaction before providers finish. The copy owns the preview now.
    if let previous, !previous.parts.isEmpty || previous.item.ended { return nil }
    guard !session.items.isEmpty, session.items.allSatisfy({ representation($0) != nil })
    else {
      previous?.item.end()?.finish()
      return nil
    }
    if let previous { return previous }
    let drop = FileDrop()
    objc_setAssociatedObject(session, address, drop, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return drop
  }

  private static func representation(_ item: UIDragItem) -> String? {
    let provider = item.itemProvider
    let types = provider.registeredTypeIdentifiers.compactMap { UTType($0) }
    let fileURL = types.contains(.fileURL)
    if !fileURL && types.contains(where: { $0.conforms(to: .url) }) { return nil }
    if let file = types.first(where: {
      $0.conforms(to: .data) && !$0.conforms(to: .url) && !$0.conforms(to: .text)
    }) {
      return file.identifier
    }
    if fileURL { return UTType.fileURL.identifier }
    // UIKit can synthesize a file from an inline text or HTML selection.
    guard
      provider.preferredPresentationStyle == .attachment
        || !provider.registeredTypeIdentifiers(fileOptions: .openInPlace).isEmpty
    else { return nil }
    return types.first { $0.conforms(to: .text) }?.identifier
  }

  func load(_ items: [UIDragItem], deliver: @escaping @MainActor (PickedFiles) -> Bool) {
    pending = items.count
    parts = Array(repeating: nil, count: pending)
    let directory = directory
    // UIKit grants access during performDrop. Each URL lasts only through its callback.
    for (index, drag) in items.enumerated() {
      let copy: @Sendable (URL?) -> Void = { url in
        let part = try? url.map {
          try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
          return try PickedFiles.Part($0, at: index, in: directory)
        }
        DispatchQueue.main.async { self.received(part, index, deliver) }
      }
      guard let type = Self.representation(drag) else {
        received(nil, index, deliver)
        continue
      }
      if type == UTType.fileURL.identifier {
        drag.itemProvider.loadObject(ofClass: NSURL.self) { value, _ in
          guard let url = value as? URL, url.isFileURL else { return copy(nil) }
          let scoped = url.startAccessingSecurityScopedResource()
          defer { if scoped { url.stopAccessingSecurityScopedResource() } }
          copy(url)
        }
      } else {
        drag.itemProvider.loadFileRepresentation(forTypeIdentifier: type) { url, _ in copy(url) }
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
      if !item.ended { item.end()?.finish() }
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
  guard let visit = path.receiver, let view = host.views[visit.row.node], let window = view.window,
    let drop = FileDrop.transfer(session)
  else {
    item.end()?.finish()
    return
  }
  let header = scene.header
  drop.load(session.items) { [weak host, weak view, weak window] files in
    let id = visit.row.node
    guard let host, let view, let window, view.window === window, host.views[id] === view,
      let current = host.snapshot, header.session == current.header.session,
      header.generation == current.header.generation
    else { return false }
    // A drop target need not be pressable. Recheck its policy at the release coordinates.
    var live = DropPath()
    live.include(id, current, item, client: visit.client) { visit.offset }
    guard live.receiver?.matches(visit) == true else { return false }
    // The action can read the selection immediately. Only a reader keeps it afterwards.
    let retained = registerPickedFiles(host, files.directory, files.paths)
    if item.commit(live, on: host, scene: current, files: files.payload) { return retained }
    forgetPickedFiles(host, files.directory)
    return false
  }
}
