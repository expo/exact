import AppKit
import UniformTypeIdentifiers

@MainActor
final class MacFileDrops {
  private let root: URL
  private var sequence: Int?
  private var preview: LocalLinkTransfer?
  private var directories: [URL] = []

  init(
    root: URL = FileManager.default.temporaryDirectory
      .appendingPathComponent(Bundle.main.bundleIdentifier ?? "")
  ) {
    self.root = root
  }

  func close() {
    exit(nil)
    for directory in directories { try? FileManager.default.removeItem(at: directory) }
    directories.removeAll()
  }

  func exit(_ sender: NSDraggingInfo?) {
    guard sender == nil || sender?.draggingSequenceNumber == sequence else { return }
    let old = preview
    preview = nil
    sequence = nil
    old?.end()?.finish()
  }

  func route(_ sender: NSDraggingInfo, on host: SessionView, commit: Bool) -> Bool? {
    let board = sender.draggingPasteboard
    let number = sender.draggingSequenceNumber
    if sequence != number { exit(nil) }
    guard sender.draggingSource == nil, sender.draggingSourceOperationMask.contains(.copy),
      board.availableType(from: [.fileURL]) != nil,
      !board.canReadObject(
        forClasses: [NSURL.self],
        options: [
          .urlReadingFileURLsOnly: true,
          .urlReadingContentsConformToTypes: [UTType.directory.identifier],
        ])
    else {
      exit(sender)
      return nil
    }

    let item = preview ?? LocalLinkTransfer(type: "Files", data: "")
    let point = sender.draggingLocation
    guard !commit || flushAppScrollReports(host, beforeDrop: true),
      let window = sender.draggingDestinationWindow, let view = host.activePointerRoot(in: window),
      host.session != nil, let scene = host.snapshot, !item.ended,
      let path = host.dropPath(point, view, scene, item), let receiver = path.receiver
    else {
      exit(sender)
      return nil
    }
    if !commit {
      sequence = number
      preview = item
      item.propose(path, on: host, root: view, scene: scene)
      return true
    }

    // Reading the provider can reenter the app. Pin the receiver before doing so.
    let header = scene.header
    let destination = {
      [weak host, weak view, weak window] () -> (SessionView, Snapshot, DropPath)? in
      guard let host, !host.retired, let view, let window, !item.ended,
        flushAppScrollReports(host, beforeDrop: true),
        host.activePointerRoot(in: window) === view,
        let scene = host.snapshot, scene.header.session == header.session,
        scene.header.generation == header.generation,
        let path = host.dropPath(point, view, scene, item),
        let visit = path.receiver, visit.matches(receiver)
      else { return nil }
      return (host, scene, path)
    }
    guard
      let urls = board.readObjects(
        forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL],
      !urls.isEmpty, urls.count == board.pasteboardItems?.count,
      urls.allSatisfy({ $0.isFileURL && ["", "localhost"].contains($0.host ?? "") }),
      sender.draggingSourceOperationMask.contains(.copy), destination() != nil
    else {
      exit(sender)
      return false
    }

    // The drag ends before an asynchronous import finishes.
    preview = nil
    sequence = nil
    Task { [root] in
      let files = await Task.detached(priority: .userInitiated) {
        let accessed = urls.filter { $0.startAccessingSecurityScopedResource() }
        defer { for url in accessed { url.stopAccessingSecurityScopedResource() } }
        return try? PickedFiles.copy(urls, under: root)
      }.value
      guard let files, let (host, scene, path) = destination(),
        item.commit(path, on: host, scene: scene, files: files.payload),
        !host.retired
      else {
        if let files { try? FileManager.default.removeItem(at: files.directory) }
        item.end()?.finish()
        return
      }
      if !registerMacFiles(host, files, urls.count) {
        directories.append(files.directory)
      }
    }
    return true
  }
}

extension SessionView {
  override func draggingEnded(_ sender: NSDraggingInfo) {
    exitLocalDrag(sender)
  }
}
