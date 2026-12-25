import UIKit
import UniformTypeIdentifiers

typealias PasteBoard = UIPasteboard

func pastedHTML(_ board: UIPasteboard) -> Data? {
  board.data(forPasteboardType: UTType.html.identifier)
}

final class PasteField: PasteFieldBase {
  private let pastes = FieldPastes()

  override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
    FieldPastes.offers(action, self) || super.canPerformAction(action, withSender: sender)
  }

  override func paste(_ sender: Any?) {
    if !pastes.deliver(self) { super.paste(sender) }
  }

  override func pasteAndMatchStyle(_ sender: Any?) {
    if !pastes.deliver(self, plain: true) { super.pasteAndMatchStyle(sender) }
  }
}

@MainActor final class FieldPastes {
  private let order = PasteOrder()

  /// UIKit offers Paste only for the types its editor reads, and a plain editor reads no image.
  static func offers(_ action: Selector, _ input: TextInputView) -> Bool {
    action == #selector(UIResponderStandardEditActions.paste(_:)) && target(input) != nil
      && UIPasteboard.general.types(forItemSet: nil)?.joined().contains(where: isFile) == true
  }

  /// Returns whether the handler took files, which leaves UIKit nothing to insert.
  func deliver(_ input: TextInputView, plain: Bool = false) -> Bool {
    guard let (host, node) = Self.target(input) else { return false }
    let ((text, items), html) = PasteHTML.read(.general, plain: plain, Self.contents)
    let files = PastedFiles(under: FileManager.default.temporaryDirectory)
    let report = { @MainActor [weak host] (paths: [String]?) in
      guard let paths else {
        UINotificationFeedbackGenerator().notificationOccurred(.error)
        return false
      }
      guard host?.post(paste: text, html, files: paths, to: node) == true else { return false }
      if !paths.isEmpty { registerPickedFiles(host, files.directory, paths) }
      return true
    }
    guard !items.isEmpty else {
      if !text.isEmpty { order.send(report: report) }
      return false
    }
    // Every load starts inside the reader's own paste, so the system does not ask for permission.
    let copies = items.enumerated().map { PastedItem($1.0, $1.1, to: files, $0) }
    order.send(files, { try copies.map { $0.wait() }.map { try $0.get() } }, report: report)
    return true
  }

  private static func target(_ input: TextInputView) -> (SessionView, ExactSceneNode)? {
    let id = UInt32(clamping: input.tag)
    guard input.markedTextRange == nil, let host = input.textInputHost,
      let scene = host.snapshot, let node = scene.node(id),
      let hints: ExactSceneFieldHints = scene.row(id, .fieldhints), hints.editor_events & 4 != 0,
      host.textInputPermitsEdit(input)
    else { return nil }
    return (host, node)
  }

  private static func contents() -> (text: String, items: [(NSItemProvider, String)]) {
    let board = UIPasteboard.general
    let text = board.string ?? ""
    // Office apps add a picture of the text they copy.
    guard text.isEmpty || pastesAddress(board.url, as: text) else { return (text, []) }
    let items = board.itemProviders.compactMap { item in
      item.registeredTypeIdentifiers.first(where: isFile).map { (item, $0) }
    }
    // UIKit gives the text of a copied file as its path in the other app.
    return (!items.isEmpty && board.url?.isFileURL == true ? "" : text, items)
  }

  private static func isFile(_ identifier: String) -> Bool {
    guard let type = UTType(identifier), type.preferredFilenameExtension != nil else {
      return false
    }
    return type.conforms(to: .data) && !type.conforms(to: .text) && !type.conforms(to: .url)
  }
}

/// UIKit deletes its own file when the load handler returns, so the handler makes the copy.
private final class PastedItem: @unchecked Sendable {
  private let loaded = DispatchSemaphore(value: 0)
  private var path: Result<String, any Error> = .failure(CocoaError(.fileReadUnknown))

  init(_ item: NSItemProvider, _ type: String, to files: PastedFiles, _ index: Int) {
    let named = item.suggestedName != nil
    let kind = UTType(type)?.conforms(to: .image) == true ? "image" : "file"
    item.loadFileRepresentation(forTypeIdentifier: type) { url, error in
      self.path = Result {
        guard let url else { throw error ?? CocoaError(.fileReadUnknown) }
        let name = named ? url.lastPathComponent : "\(kind).\(url.pathExtension)"
        return try files.add(index, name) { try FileManager.default.copyItem(at: url, to: $0) }
      }
      self.loaded.signal()
    }
  }

  func wait() -> Result<String, any Error> {
    loaded.wait()
    return path
  }
}

extension SessionView {
  fileprivate func post(
    paste text: String, _ html: PasteHTML, files: [String], to field: ExactSceneNode
  ) -> Bool {
    guard let scene = snapshot, let node = scene.node(field.node),
      node.generation == field.generation, node.flags & SceneFlag.disabled == 0,
      !scene.fieldInert(node.node), let target = scene.nativeTarget(node.node)
    else { return false }
    return nativeInput(
      target, .paste, request: html.request,
      value: files.joined(separator: "\n") + "\0" + html.payload(text))
  }
}
