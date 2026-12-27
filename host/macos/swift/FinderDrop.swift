import AppKit
import UniformTypeIdentifiers

/// Finder can name a file by reference, without its name. The conversion to `URL` finds the path.
/// If the file is gone, the result is no file URL.
private func finderFile(_ link: NSURL) -> URL? {
  guard link.isFileURL, ["", "localhost"].contains(link.host ?? "") else { return nil }
  return link as URL
}

private struct FinderFilter {
  let types: [String]

  init?(_ row: ExactSceneDropTarget, in scene: Snapshot) {
    var count = 0
    let end = Int(row.type_end)
    guard end > 0,
      let start = exact_snapshot_side_text(
        scene.raw, SceneTable.droptarget.rawValue, UInt64(row.node), &count), end <= count
    else { return nil }
    let policy = String(decoding: UnsafeBufferPointer(start: start, count: end), as: UTF8.self)
    types = policy.lowercased().split(separator: ",").map {
      $0.trimmingCharacters(in: .whitespacesAndNewlines)
    }
    guard !types.contains(where: { $0.hasPrefix("x-exact/") && $0 != "x-exact/file" })
    else { return nil }
  }

  /// On release, a file that is gone passes unless its name shows a wrong type. Its copy then fails.
  func accepts(_ url: URL, hovering: Bool) -> Bool {
    guard url.isFileURL else { return true }
    let name = url.lastPathComponent.lowercased()
    var needsType = false
    for token in types {
      if token == "files" || token == "*/*" || token == "x-exact/file" { return true }
      if token.hasPrefix(".") {
        if name.hasSuffix(token) { return true }
      } else {
        needsType = true
      }
    }
    guard needsType else { return false }
    var type = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType
    if type == nil && !hovering {
      guard let values = try? url.resourceValues(forKeys: [.contentTypeKey]) else { return true }
      type = values.contentType?.preferredMIMEType
    }
    guard let mime = type?.lowercased() else { return hovering }
    return types.contains { token in
      token.hasSuffix("/*") ? mime.hasPrefix(token.dropLast()) : token == mime
    }
  }
}

@MainActor
final class MacFileDrops {
  private var sequence: Int?
  private var preview: LocalLinkTransfer?
  // The last drop while it copies. Its target stays highlighted until the drop
  // arrives or another drag begins.
  private weak var copying: LocalLinkTransfer?
  private var offer: (number: Int, urls: [URL]?, types: [String], accepted: Bool)?

  func close() {
    offer = nil
    exit(nil)
  }

  func ended(_ sender: NSDraggingInfo) {
    if offer?.number == sender.draggingSequenceNumber { offer = nil }
  }

  /// Another drag owns the targets from here on.
  func begin() {
    copying?.preview?.finish()
    copying = nil
  }

  func exit(_ sender: NSDraggingInfo?) {
    guard sender == nil || sender?.draggingSequenceNumber == sequence else { return }
    let old = preview
    preview = nil
    sequence = nil
    old?.end()?.finish()
  }

  // Bound disk reads during hover. Moving to a different target only changes the filter.
  private func offersFiles(_ sender: NSDraggingInfo, _ filter: FinderFilter) -> Bool {
    let number = sender.draggingSequenceNumber
    if offer?.number != number {
      let board = sender.draggingPasteboard
      var urls: [URL]?
      if board.availableType(from: [.fileURL]) != nil, let items = board.pasteboardItems {
        let known = items.prefix(200).compactMap {
          $0.string(forType: .fileURL).flatMap(NSURL.init(string:)).flatMap(finderFile)
        }
        if known.count == min(items.count, 200),
          !known.contains(where: {
            (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true
          })
        {
          urls = known
        }
      }
      offer = (number, urls, [], false)
    }
    guard let urls = offer?.urls else { return false }
    if offer?.types != filter.types {
      offer = (number, urls, filter.types, urls.allSatisfy { filter.accepts($0, hovering: true) })
    }
    return offer?.accepted == true
  }

  func route(_ sender: NSDraggingInfo, on host: SessionView, commit: Bool) -> Bool? {
    let number = sender.draggingSequenceNumber
    if sequence != number {
      exit(nil)
      begin()
    }
    guard sender.draggingSource == nil, sender.draggingSourceOperationMask.contains(.copy)
    else {
      exit(sender)
      return nil
    }

    let item = preview ?? LocalLinkTransfer(type: "Files", data: "")
    let point = sender.draggingLocation
    guard !commit || flushAppScrollReports(host, beforeDrop: true),
      let window = sender.draggingDestinationWindow, let view = host.activePointerRoot(in: window),
      host.session != nil, let scene = host.snapshot, !item.ended,
      let path = host.dropPath(point, view, scene, item, commit: commit),
      let receiver = path.receiver,
      let filter = FinderFilter(receiver.row, in: scene), offersFiles(sender, filter)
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
    let id = receiver.row.node
    let mount = host.views[id].map(ObjectIdentifier.init)
    let destination = {
      [weak host, weak view, weak window] (recheckHit: Bool) -> (SessionView, Snapshot, DropPath)?
      in
      guard let host, !host.retired, let view, let window,
        flushAppScrollReports(host, beforeDrop: true),
        host.activePointerRoot(in: window) === view,
        let scene = host.snapshot, scene.header.session == header.session,
        scene.header.generation == header.generation,
        host.views[id].map(ObjectIdentifier.init) == mount
      else { return nil }
      var live = DropPath()
      if recheckHit {
        guard let hit = host.dropPath(point, view, scene, item, commit: true) else { return nil }
        live = hit
      } else {
        // Scrolling during the copy can put another row under the release point.
        live.include(id, scene, item, client: receiver.client) { receiver.offset }
      }
      guard let visit = live.receiver, visit.matches(receiver),
        FinderFilter(visit.row, in: scene)?.types == filter.types
      else { return nil }
      return (host, scene, live)
    }
    let board = sender.draggingPasteboard
    guard
      let urls =
        (board.readObjects(
          forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [NSURL])?
        .compactMap(finderFile),
      !urls.isEmpty, urls.count == board.pasteboardItems?.count,
      urls.allSatisfy({ filter.accepts($0, hovering: false) }),
      sender.draggingSourceOperationMask.contains(.copy), !item.ended, destination(true) != nil
    else {
      exit(sender)
      return false
    }

    // The drag ends before an asynchronous import finishes.
    copying = item
    preview = nil
    sequence = nil
    Task { [imports = host.importedFiles] in
      let files = try? await imports.copy(urls)
      guard let files else {
        item.end()?.finish()
        // The app can remove the target when it hears the leave.
        if let (host, scene, _) = destination(false) {
          _ = host.postLocalDrag(id, .fileerror, "", scene)
        }
        return
      }
      guard !item.ended, let (host, scene, path) = destination(false) else {
        imports.discard(files)
        item.end()?.finish()
        return
      }
      imports.hand(files, to: host) {
        item.commit(path, on: host, scene: scene, files: files.payload)
      }
    }
    return true
  }
}
