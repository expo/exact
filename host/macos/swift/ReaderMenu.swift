import AppKit
import WebKit

final class MacReaderContent: WKWebView {
  override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
    super.willOpenMenu(menu, with: event)
    // WebKit identifies its commands independently of the language and selected text.
    guard
      let copy = menu.items.firstIndex(where: {
        $0.identifier?.rawValue == "WKMenuItemIdentifierCopy"
      })
    else { return }
    let lookup = menu.items.firstIndex { $0.identifier?.rawValue == "WKMenuItemIdentifierLookUp" }
    var index = lookup.map { $0 + 1 } ?? copy
    for command in readerCommands() {
      let item = menu.insertItem(
        withTitle: command.title, action: #selector(ReaderMenuAction.choose), keyEquivalent: "",
        at: index)
      item.target = command
      // A menu item holds its target weakly.
      item.representedObject = command
      item.isEnabled = command.enabled
      item.state = command.flags & 2 != 0 ? .on : .off
      index += 1
    }
  }
}

extension ReaderMenuAction: NSMenuItemValidation {
  func validateMenuItem(_ item: NSMenuItem) -> Bool { current()?.host.retired == false }
}

extension SessionView {
  func pressReaderAction(_ id: UInt32, _ scene: Snapshot, _ value: String) {
    guard !retired, let session, let button = scene.node(id) else { return }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: id, generation: button.generation)
    finishActivation(
      postAppNativeEvent(session, target, SceneNativeEvent.activate.rawValue, value, scene))
  }
}
