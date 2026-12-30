import QuickLookUI

@MainActor final class MacFilePreview: NSObject, NSWindowDelegate {
  private var path = ""
  private var title = ""
  private var pending: Task<Void, Never>?
  fileprivate var panel: FilePanel?

  func apply(_ host: SessionView, _ kind: UInt32, _ arg: UInt32) -> Bool {
    switch kind {
    case 118:
      path = ""
      title = ""
    case 119: path.unicodeScalars.append(Unicode.Scalar(arg)!)
    case 120: title.unicodeScalars.append(Unicode.Scalar(arg)!)
    case 121:
      guard let owner = macInputWindow(host) else { return true }
      pending?.cancel()
      pending = Task { [weak self, weak owner, path, title] in
        let copy = await PreviewCopy.read(path)
        guard !Task.isCancelled, let self, let owner, owner.isVisible else { return }
        guard let copy else {
          NSLog("showFile could not copy the file. Check the path and its fs.read grant.")
          return
        }
        let window = panel ?? FilePanel()
        window.delegate = self
        panel = window
        window.title = title.isEmpty ? copy.url.lastPathComponent : title
        window.preview.previewItem = copy.url as NSURL
        window.file = copy
        // The person can have moved to another control or to a sheet since the preview opened.
        if !window.isKeyWindow || window.owner !== owner { window.serve(owner) }
        window.makeKeyAndOrderFront(nil)
      }
    default: return false
    }
    return true
  }

  func close() {
    pending?.cancel()
    panel?.close()
  }

  func windowWillClose(_ notification: Notification) {
    pending?.cancel()
    panel?.file = nil
    panel = nil
  }
}

// Keep the list's default action behind the worker's answer to `keydown`.
@MainActor private func previewForwardsKeys(_ host: SessionView, _ window: NSWindow) -> Bool {
  host.editorData.filePreview.panel?.owner === window
}

/// Using a preview view keeps the panel's frame independent of the document size.
@MainActor private final class FilePanel: NSPanel {
  let preview: QLPreviewView
  var file: PreviewCopy?
  fileprivate weak var owner: NSWindow?
  private weak var focus: NSResponder?

  init() {
    let rect = NSRect(x: 0, y: 0, width: 640, height: 480)
    preview = QLPreviewView(frame: rect)
    super.init(
      contentRect: rect, styleMask: [.titled, .closable, .resizable], backing: .buffered,
      defer: true)
    isReleasedWhenClosed = false
    contentView = preview
    center()
  }

  override var canBecomeKey: Bool { true }

  func serve(_ window: NSWindow) {
    owner = window
    focus = window.firstResponder
  }

  override func sendEvent(_ event: NSEvent) {
    guard event.type == .keyDown || event.type == .keyUp else {
      return super.sendEvent(event)
    }
    func restore(_ owner: NSWindow) {
      if let focus, owner.firstResponder !== focus { owner.makeFirstResponder(focus) }
    }
    switch event.keyCode {
    case 49, 53:
      if event.type == .keyDown {
        close()
        // Ordering a closed sheet to the front would open it again.
        guard let owner, owner.isVisible else { return }
        owner.makeKeyAndOrderFront(nil)
        restore(owner)
      }
    case 123...126:
      // An event from this panel still has the panel's window number.
      guard let owner, owner.isVisible,
        let key = NSEvent.keyEvent(
          with: event.type, location: .zero, modifierFlags: event.modifierFlags,
          timestamp: event.timestamp, windowNumber: owner.windowNumber, context: nil,
          characters: event.characters ?? "",
          charactersIgnoringModifiers: event.charactersIgnoringModifiers ?? "",
          isARepeat: event.isARepeat, keyCode: event.keyCode)
      else { return }
      restore(owner)
      owner.sendEvent(key)
    default: super.sendEvent(event)
    }
  }
}

/// A request owns its private clone until it is replaced, cancelled or dismissed.
private final class PreviewCopy: Sendable {
  let url: URL
  private init(_ url: URL) { self.url = url }

  deinit { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }

  static func read(_ path: String) async -> PreviewCopy? {
    let app = Bundle.main
    guard let id = app.bundleIdentifier,
      let reads = app.infoDictionary?["ExactShowFileReads"] as? [String],
      reads.contains(where: {
        path.utf8.elementsEqual($0.utf8) || path.utf8.starts(with: ($0 + "/").utf8)
      })
    else { return nil }
    let files = ExactAppFiles(home: NSHomeDirectory(), mac: (id, NSTemporaryDirectory()))
    guard let opened = try? files.open(path), opened.info.st_nlink == 1 else { return nil }
    let manager = FileManager.default
    let dir = manager.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    do {
      try manager.createDirectory(
        at: dir, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    } catch { return nil }
    let copy = PreviewCopy(dir.appendingPathComponent((opened.path as NSString).lastPathComponent))
    let source = opened.file.fileDescriptor
    if fclonefileat(source, AT_FDCWD, copy.url.path, 0) == 0 {
      return chmod(copy.url.path, 0o400) == 0 ? copy : nil
    }
    // A home on another volume or file system cannot be cloned from.
    let target = Darwin.open(copy.url.path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0o400)
    guard target >= 0 else { return nil }
    defer { Darwin.close(target) }
    return fcopyfile(source, target, nil, copyfile_flags_t(COPYFILE_DATA)) == 0 ? copy : nil
  }
}
