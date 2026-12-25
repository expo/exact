import AppKit
import ExactModules

/// Saves the document of one window. AppKit chooses when to save and tracks unsaved edits.
@MainActor
public protocol ExactDocumentWriter: AnyObject, Sendable {
  associatedtype Snapshot: Sendable

  /// Copy what the next save needs. Edits made after this call belong to a later save.
  func snapshot() throws -> Snapshot

  /// Write a whole package. This runs away from the main actor and must not wait for it.
  nonisolated func write(_ snapshot: Snapshot, to package: ExactDocumentPackage) async throws
}

/// The package that one save produces. It replaces the saved one after the write returns.
public struct ExactDocumentPackage: Sendable {
  /// An empty folder to fill.
  public let url: URL
  /// The package as last saved. Read it only during the write.
  public let saved: URL?
  fileprivate let linked: Bool

  /// Bring an unchanged file or folder over from the saved package.
  /// Returns false when the saved package does not have it.
  public func keep(_ path: String) throws -> Bool {
    let files = FileManager.default
    guard let old = saved?.appendingPathComponent(path), files.fileExists(atPath: old.path)
    else { return false }
    let new = url.appendingPathComponent(path)
    try files.createDirectory(
      at: new.deletingLastPathComponent(), withIntermediateDirectories: true)
    // A document saved under another name must not share its files with the first one.
    if linked, (try? files.linkItem(at: old, to: new)) != nil { return true }
    try? files.removeItem(at: new)
    try files.copyItem(at: old, to: new)
    return true
  }
}

/// The window that edits a document. The host commits its focused field and pending turns.
@_spi(Documents) @MainActor
public protocol ExactDocumentEditor: NSView {
  /// Returns true once Swift has every edit made in the window.
  func commitDocumentEdits() -> Bool
  /// Adopt the document's title and commands.
  func documentOpened()
}

extension ExactModuleContext {
  /// Give this window a document, saved at `url` or not saved yet. Call
  /// `updateChangeCount(.changeDone)` on the result after each edit.
  public func openDocument(_ writer: some ExactDocumentWriter, at url: URL? = nil) throws
    -> NSDocument
  {
    guard let editor = displayView as? any ExactDocumentEditor, let window = editor.window else {
      throw ModuleCallError.declaredRefusal(reason: "A document needs an open window")
    }
    let old = window.windowController?.document as? ExactPackageDocument
    guard old?.replaceable != false else { throw ModuleCallError.busy(resource: "document") }
    let document = try ExactPackageDocument(editor, saved: url) { [weak writer] in
      guard let writer else { throw CocoaError(.userCancelled) }
      let snapshot = try writer.snapshot()
      return { try await writer.write(snapshot, to: $0) }
    }
    let controller = window.windowController ?? NSWindowController(window: window)
    document.addWindowController(controller)
    old?.close()
    NSDocumentController.shared.addDocument(document)
    editor.documentOpened()
    return document
  }
}

private final class ExactPackageDocument: NSDocument {
  typealias Write = @Sendable (ExactDocumentPackage) async throws -> Void

  private struct Kind {
    let type: String, name: String, suffix: String

    init() throws {
      let types = Bundle.main.object(forInfoDictionaryKey: "UTExportedTypeDeclarations")
      guard let row = (types as? [[String: Any]])?.first,
        let type = row["UTTypeIdentifier"] as? String,
        let name = row["UTTypeDescription"] as? String,
        let tags = row["UTTypeTagSpecification"] as? [String: [String]],
        let suffix = tags["public.filename-extension"]?.first
      else { throw ModuleCallError.declaredRefusal(reason: "Set host.macos.document in app.json") }
      (self.type, self.name, self.suffix) = (type, name, suffix)
    }
  }

  private let kind: Kind
  private let take: () throws -> Write
  private weak var editor: (any ExactDocumentEditor)?
  // AppKit asks for the change token on main, then writes on a queue of its own.
  private nonisolated(unsafe) var next: Result<Write, Error> = .failure(CocoaError(.userCancelled))
  private var saves = 0
  private var waiting: [(Bool) -> Void] = []
  private var deadline: Date?
  private var timer: Timer?

  init(_ editor: any ExactDocumentEditor, saved url: URL?, take: @escaping () throws -> Write)
    throws
  {
    kind = try Kind()
    self.editor = editor
    self.take = take
    super.init()
    fileType = kind.type
    guard let url else { return }
    fileURL = url
    fileModificationDate =
      try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
  }

  // An untitled draft kept in Autosave Information could not be reopened, so none is kept and closing asks.
  override class var autosavesInPlace: Bool { true }
  override class var autosavesDrafts: Bool { false }
  override func autosave(
    withImplicitCancellability cancellable: Bool, completionHandler: @escaping (Error?) -> Void
  ) {
    guard fileURL != nil else { return completionHandler(nil) }
    super.autosave(withImplicitCancellability: cancellable, completionHandler: completionHandler)
  }
  override class func isNativeType(_ type: String) -> Bool { true }
  override func writableTypes(for _: NSDocument.SaveOperationType) -> [String] { [kind.type] }
  override func fileNameExtension(
    forType _: String, saveOperation _: NSDocument.SaveOperationType
  ) -> String? { kind.suffix }

  var replaceable: Bool { saves == 0 && !isDocumentEdited }

  /// Calls back with true once Swift has the window's edits and no save is writing, or with false
  /// if the edits take over two seconds. AppKit would block the main thread to wait for a save.
  func afterEdits(_ done: @escaping (Bool) -> Void) {
    waiting.append(done)
    resume()
  }

  @objc private func resume() {
    while saves == 0, let done = waiting.first {
      let ready = editor?.commitDocumentEdits() != false
      let limit = deadline ?? Date(timeIntervalSinceNow: 2)
      deadline = ready || Date() > limit ? nil : limit
      guard deadline == nil else { break }
      waiting.removeFirst()
      done(ready)
    }
    if waiting.isEmpty {
      timer?.invalidate()
      timer = nil
    } else if timer == nil {
      let timer = Timer(
        timeInterval: 0.01, target: self, selector: #selector(resume), userInfo: nil,
        repeats: true)
      for mode in [RunLoop.Mode.common, .modalPanel] { RunLoop.main.add(timer, forMode: mode) }
      self.timer = timer
    }
  }

  // An edit that arrives after its deadline marks the document again, so a save can go ahead.
  override func save(
    withDelegate delegate: Any?, didSave: Selector?, contextInfo: UnsafeMutableRawPointer?
  ) {
    afterEdits { _ in
      super.save(withDelegate: delegate, didSave: didSave, contextInfo: contextInfo)
    }
  }

  override func runModalSavePanel(
    for operation: NSDocument.SaveOperationType, delegate: Any?, didSave: Selector?,
    contextInfo: UnsafeMutableRawPointer?
  ) {
    afterEdits { _ in
      super.runModalSavePanel(
        for: operation, delegate: delegate, didSave: didSave, contextInfo: contextInfo)
    }
  }

  override func canClose(
    withDelegate delegate: Any, shouldClose: Selector?, contextInfo: UnsafeMutableRawPointer?
  ) {
    afterEdits { ready in
      if ready {
        super.canClose(
          withDelegate: delegate, shouldClose: shouldClose, contextInfo: contextInfo)
      } else {
        refuseToClose(self, delegate, shouldClose, contextInfo)
      }
    }
  }

  override func save(
    to url: URL, ofType type: String, for operation: NSDocument.SaveOperationType,
    completionHandler: @escaping (Error?) -> Void
  ) {
    saves += 1
    super.save(to: url, ofType: type, for: operation) { error in
      self.saves -= 1
      completionHandler(error)
    }
  }

  override func canAsynchronouslyWrite(
    to _: URL, ofType _: String, for _: NSDocument.SaveOperationType
  ) -> Bool { true }

  // The token says which edits this save covers, so take the snapshot in the same turn.
  override func changeCountToken(for operation: NSDocument.SaveOperationType) -> Any {
    next = Result { try take() }
    return super.changeCountToken(for: operation)
  }

  override nonisolated func write(
    to url: URL, ofType _: String, for operation: NSDocument.SaveOperationType,
    originalContentsURL saved: URL?
  ) throws {
    let write = try next.get()
    unblockUserInteraction()
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    let inPlace = operation == .saveOperation || operation == .autosaveInPlaceOperation
    let package = ExactDocumentPackage(url: url, saved: saved ?? fileURL, linked: inPlace)
    let finished = DispatchSemaphore(value: 0)
    nonisolated(unsafe) var failure: Error?
    Task.detached {
      do { try await write(package) } catch { failure = error }
      finished.signal()
    }
    finished.wait()
    if let failure { throw failure }
  }
}

/// Quitting reviews the documents that AppKit knows are edited. An edit can still be on its way.
@_spi(Documents)
public final class ExactDocumentController: NSDocumentController {
  private var packages: [ExactPackageDocument] {
    documents.compactMap { $0 as? ExactPackageDocument }
  }

  public override var hasEditedDocuments: Bool { !packages.isEmpty || super.hasEditedDocuments }

  public override func reviewUnsavedDocuments(
    withAlertTitle title: String?, cancellable: Bool, delegate: Any?,
    didReviewAllSelector: Selector?, contextInfo: UnsafeMutableRawPointer?
  ) {
    func review(_ rest: ArraySlice<ExactPackageDocument>) {
      guard let document = rest.first else {
        return super.reviewUnsavedDocuments(
          withAlertTitle: title, cancellable: cancellable, delegate: delegate,
          didReviewAllSelector: didReviewAllSelector, contextInfo: contextInfo)
      }
      document.afterEdits { ready in
        if ready { return review(rest.dropFirst()) }
        refuseToClose(self, delegate, didReviewAllSelector, contextInfo)
      }
    }
    review(packages[...])
  }
}

@MainActor private func refuseToClose(
  _ sender: AnyObject, _ delegate: Any?, _ selector: Selector?, _ info: UnsafeMutableRawPointer?
) {
  let alert = NSAlert()
  alert.messageText = "The edit is still in progress"
  alert.informativeText = "Finish typing and let the current save complete before closing."
  alert.runModal()
  guard let delegate = delegate as? NSObject, let selector else { return }
  typealias Reply =
    @convention(c) (
      NSObject, Selector, AnyObject, Bool, UnsafeMutableRawPointer?
    ) -> Void
  unsafeBitCast(delegate.method(for: selector), to: Reply.self)(
    delegate, selector, sender, false, info)
}
