import AppKit
import WebKit

final class MacReaderContent: WKWebView {
  override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
    super.willOpenMenu(menu, with: event)
    let commands = readerCommands()
    guard !commands.isEmpty else { return }
    func position(_ id: String) -> Int? {
      menu.items.firstIndex { $0.identifier?.rawValue == id }
    }
    func insertActions(in menu: NSMenu, at index: Int) {
      for (offset, command) in commands.enumerated() {
        let item = menu.insertItem(
          withTitle: command.title, action: #selector(ReaderMenuAction.choose), keyEquivalent: "",
          at: index + offset)
        item.target = command
        // A menu item holds its target weakly.
        item.representedObject = command
        // WebKit disables automatic item validation on its context menu.
        item.isEnabled = command.enabled
        item.state = command.flags & 2 != 0 ? .on : .off
      }
    }
    if let lookup = position("WKMenuItemIdentifierLookUp") {
      insertActions(in: menu, at: lookup + 1)
    } else if let copy = position("WKMenuItemIdentifierCopy") {
      insertActions(in: menu, at: copy)
    } else if let link = position("WKMenuItemIdentifierCopyLink") {
      // WebKit offers the same link menu for selected text and for a linked picture.
      let item = menu.items[link]
      evaluateJavaScript(
        "getSelection().toString().length > 0", in: nil,
        in: .world(name: "exact.webview.measure")
      ) { [weak menu] result in
        guard case .success(let selected as Bool) = result, selected, let menu,
          let index = menu.items.firstIndex(of: item)
        else { return }
        insertActions(in: menu, at: index)
      }
    }
  }
}

extension ReaderMenuAction: NSMenuItemValidation {
  func validateMenuItem(_ item: NSMenuItem) -> Bool { current()?.host.retired == false }
}

extension SessionView {
  var readerActivation: UInt64 { editorData.textExport.activation(self) }

  func pressReaderAction(_ id: UInt32, _ scene: Snapshot, _ value: String, _ activation: UInt64) {
    guard !retired, let session, let button = scene.node(id) else { return }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: id, generation: button.generation)
    finishActivation(
      postAppNativeEventWithRequest(
        session, target, SceneNativeEvent.activate.rawValue, activation, value, scene))
  }
}
