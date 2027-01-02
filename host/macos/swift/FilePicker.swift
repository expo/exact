import AppKit
import UniformTypeIdentifiers

/// A push button that opens the file panel as a sheet on its own window and hands copies of
/// the chosen files to the app.
@MainActor
final class MacFilePicker: NSButton {
  private(set) var nodeId: UInt32 = 0
  private var generation: UInt32 = 0
  private weak var host: SessionView?
  private var flags: UInt32 = 0
  /// The open panel, or the last one while its files are copied.
  private(set) var sheet: NSWindow?
  var panel: NSOpenPanel? { sheet as? NSOpenPanel }

  override var canBecomeKeyView: Bool { isMacTabStop || super.canBecomeKeyView }

  override func hitTest(_ point: NSPoint) -> NSView? {
    refusesFirstResponder ? nil : super.hitTest(point)
  }

  func resetForRecycle(newId: UInt32) {
    close()
    host = nil
    nodeId = newId
  }

  override func viewWillMove(toWindow newWindow: NSWindow?) {
    if newWindow !== window { close() }
    super.viewWillMove(toWindow: newWindow)
  }

  func configure(
    _ view: SessionView, _ id: UInt32, _ snapshot: Snapshot, _ disabled: Bool, _ label: String,
    _ testId: String?
  ) {
    guard let node = snapshot.node(id) else { return }
    if host !== view || id != nodeId || generation != node.generation { close() }
    if host == nil {
      target = self
      action = #selector(choose)
      bezelStyle = .rounded
      lineBreakMode = .byTruncatingTail
    }
    host = view
    nodeId = id
    generation = node.generation
    isEnabled = !disabled
    title = label.isEmpty ? "Choose File" : label
    setAccessibilityLabel(title)
    setAccessibilityIdentifier(testId ?? "")
    cell?.setAccessibilityLabel(title)
    cell?.setAccessibilityIdentifier(testId ?? "")
    let row: ExactSceneFormControl? = snapshot.row(id, .formcontrol)
    flags = row?.flags ?? 0
  }

  private func close() {
    let open = sheet
    sheet = nil
    if let open, let parent = open.sheetParent { parent.endSheet(open, returnCode: .cancel) }
  }

  @objc private func choose() { open(MacPickerFocus()) }

  func open(_ focus: MacPickerFocus) {
    guard sheet == nil, let window, window.attachedSheet == nil, let (view, _, snapshot) = owner
    else { return }
    let text = snapshot.text(nodeId).split(
      separator: "\0", maxSplits: 1, omittingEmptySubsequences: false)
    let accept = String(text[0])
    let folder = FileFolder(flags, accept, owner: view)
    let types = folder.active ? [] : PickedFiles.types(accept, owner: view)
    if !folder.active, let (photos, awaitingSelection) = photoPanel(self, types, flags) {
      sheet = photos
      window.beginSheet(photos) { [weak self] _ in
        focus.restore(self?.host)
        if awaitingSelection() { self?.cancel(photos) }
      }
      return
    }
    let panel = NSOpenPanel()
    // AppKit remembers the folder and view under the input's id.
    if text.count > 1 { panel.identifier = NSUserInterfaceItemIdentifier(String(text[1])) }
    if folder.active {
      panel.canChooseDirectories = true
      panel.canChooseFiles = false
    } else {
      panel.allowedContentTypes = types
      panel.allowsMultipleSelection = flags & 32 != 0
    }
    self.sheet = panel
    panel.beginSheetModal(for: window) { [weak self] response in
      guard let self, self.sheet === panel else { return }
      focus.restore(host)
      let urls = response == .OK ? panel.urls : []
      finish(panel, cancelled: urls.isEmpty) { imports in
        guard folder.active else { return try await imports.copy(urls) }
        return try await imports.copy { directory in
          try await Task.detached(priority: .userInitiated) {
            try folder.copy(urls, to: directory)
          }.value
        }
      }
    }
  }

  /// Gives the input the file at `path`, as if a person had chosen it in the panel.
  func give(_ path: String) -> Bool {
    let url = URL(fileURLWithPath: path)
    guard sheet == nil, let host = owner?.0, !FileFolder(flags, "", owner: host).active,
      (try? url.resourceValues(forKeys: [.isRegularFileKey]))?.isRegularFile == true
    else { return false }
    let panel = NSPanel()
    sheet = panel
    finish(panel, cancelled: false) { try await $0.copy([url]) }
    return true
  }

  private func cancel(_ panel: NSWindow) {
    guard take(back: panel) != nil else { return }
    if flags & 64 != 0 { post([.filecancel], "") }
  }

  func finish(
    _ panel: NSWindow, cancelled: Bool,
    copy: @escaping @MainActor (MacImportedFiles) async throws -> PickedFiles
  ) {
    guard self.sheet === panel else { return }
    if cancelled { return cancel(panel) }
    guard let imports = host?.importedFiles else {
      self.sheet = nil
      return
    }
    Task { [weak self] in
      do {
        let files = try await copy(imports)
        // The panel limits the choice by the `multiple` it opened with, which can have changed
        // since. The input can leave during the copy.
        guard let input = self?.take(back: panel), let host = input.owner?.0
        else { return imports.discard(files) }
        imports.hand(files, to: host) {
          input.post([.controlinput, .controlchange], files.payload)
        }
      } catch {
        guard let input = self?.take(back: panel), input.owner != nil, let window = input.window
        else { return }
        if input.flags & 256 != 0 {
          input.post([.fileerror], FileFolder.failure(error))
        } else {
          await NSAlert(error: error).beginSheetModal(for: window)
        }
      }
    }
  }

  /// Makes room for another panel. Returns nil if the input was closed or reused since.
  private func take(back panel: NSWindow) -> MacFilePicker? {
    guard self.sheet === panel else { return nil }
    self.sheet = nil
    return self
  }

  private var owner: (SessionView, UnsafeMutableRawPointer, Snapshot)? {
    guard isEnabled, window != nil, let host, host.views[nodeId] === self,
      let session = host.session, let snapshot = host.snapshot, !snapshot.inert(nodeId),
      snapshot.acceptsTarget(nodeId, generation: generation)
    else { return nil }
    return (host, session, snapshot)
  }

  /// Returns whether the session took one of the events.
  @discardableResult private func post(_ events: [SceneNativeEvent], _ value: String) -> Bool {
    guard let (host, session, snapshot) = owner else { return false }
    let target = ExactSceneTarget(
      revision: snapshot.header.revision, node: nodeId, generation: generation)
    // Both events carry the same files, so queue the second before the first can redraw.
    let taken = events.filter {
      postAppNativeEventWithRequest(
        session, target, $0.rawValue, 0, value, snapshot)
    }
    host.take()
    return !taken.isEmpty
  }
}

@MainActor func scriptMacFile(_ view: NSView, _ path: String) -> Bool {
  (view as? MacFilePicker)?.give(path) == true
}

@MainActor private func photoPanel<T>(_: T, _: [UTType], _: UInt32) -> (NSWindow, () -> Bool)? {
  nil
}
