import WebKit

#if os(iOS)
  import UIKit

  extension ExactWebContentView {
    override func buildMenu(with builder: UIMenuBuilder) {
      super.buildMenu(with: builder)
      guard builder.system === UIMenuSystem.context else { return }
      let actions = readerActions()
      if !actions.isEmpty {
        builder.insertChild(
          UIMenu(options: .displayInline, children: actions), atStartOfMenu: .root)
      }
    }

    func readerActions() -> [UIAction] {
      readerCommands().map { command in
        UIAction(title: command.title, attributes: command.enabled ? [] : .disabled) { _ in
          command.choose()
        }
      }
    }
  }

  extension ExactWebViewReader {
    func enclosingSessionView(_: UInt32) -> SessionView? {
      sequence(first: self as UIView, next: \.superview).first { $0 is SessionView } as? SessionView
    }
  }

  extension SessionView {
    var readerActivation: UInt64 { 0 }

    func pressReaderAction(_ id: UInt32, _ scene: Snapshot, _ value: String, _: UInt64) {
      guard let target = scene.nativeTarget(id) else { return }
      nativeInput(target, .activate, value: value)
    }
  }
#endif

/// A chapter can change while the menu is open or while WebKit reads the selection.
@MainActor final class ReaderMenuAction: NSObject {
  typealias Target = (web: WKWebView, host: SessionView, scene: Snapshot, id: UInt32)
  let title: String
  let flags: UInt32
  let enabled: Bool
  let current: () -> Target?

  init(_ title: String, _ flags: UInt32, enabled: Bool, current: @escaping () -> Target?) {
    self.title = title
    self.flags = flags
    self.enabled = enabled
    self.current = current
  }

  @objc func choose() {
    guard let target = current() else { return }
    let activation = target.host.readerActivation
    target.web.readSelection { [current] value in
      guard let target = current() else { return }
      target.host.pressReaderAction(target.id, target.scene, value, activation)
    }
  }
}

extension WKWebView {
  func readerCommands() -> [ReaderMenuAction] {
    guard let reader = superview as? ExactWebViewReader, reader.content === self,
      let id = reader.documentNode, let host = reader.enclosingSessionView(id),
      host.views[id] === reader,
      let scene = host.snapshot, let generation = scene.node(id)?.generation, !scene.inert(id)
    else { return [] }
    return scene.selectionActions(after: id).map { button, flags in
      let title = scene.name(button.node)
      return ReaderMenuAction(title, flags, enabled: scene.runs(button)) {
        [weak self, weak reader, weak host] in
        guard let self, let reader, reader.content === self, let host,
          host.views[id] === reader, let live = host.snapshot,
          live.node(id)?.generation == generation, !live.inert(id), live.runs(button),
          live.name(button.node) == title,
          live.selectionActions(after: id).contains(where: { $0.button.node == button.node })
        else { return nil }
        return (self, host, live, button.node)
      }
    }
  }

  func readSelection(_ send: @escaping @MainActor (String) -> Void) {
    callAsyncJavaScript(
      #"""
      const s = getSelection(), body = document.body;
      if (!body || s.rangeCount !== 1 || s.isCollapsed) return;
      const r = s.getRangeAt(0), text = s.toString();
      if (!text || !body.contains(r.commonAncestorContainer)) return;
      // Range counts DOM text, including ruby readings and collapsed spaces.
      const prefix = document.createRange();
      prefix.setStart(body, 0);
      prefix.setEnd(r.startContainer, r.startOffset);
      const start = prefix.toString().length;
      const end = start + r.toString().length;
      if (start === end) return;
      const node = r.startContainer;
      const element = node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
      const vertical = getComputedStyle(element).writingMode !== "horizontal-tb";
      const lines = [];
      for (const box of r.getClientRects()) {
        if (!box.width || !box.height) continue;
        const line = lines.at(-1);
        if (line && (vertical
          ? box.left < line.right && box.right > line.left
          : box.top < line.bottom && box.bottom > line.top)) {
          line.left = Math.min(line.left, box.left);
          line.right = Math.max(line.right, box.right);
          line.top = Math.min(line.top, box.top);
          line.bottom = Math.max(line.bottom, box.bottom);
        } else {
          lines.push(box.toJSON());
        }
      }
      const rects = lines.slice(0, 256).flatMap(b =>
        [b.left, b.top, b.right - b.left, b.bottom - b.top]);
      return `selection ${start} ${end} none change ${rects.join(" ")}\n${text}`;
      """#, arguments: [:], in: nil, in: .world(name: "exact.webview.measure")
    ) { result in
      if case .success(let value as String) = result { send(value) }
    }
  }
}
