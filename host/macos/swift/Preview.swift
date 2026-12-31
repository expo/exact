import AppKit

@MainActor private final class PreviewFrame: NSView {
  var display: PreviewDisplay
  let page: SessionView
  /// Set until the engine has the new root font of a page that keeps its size.
  var fontChanged = false

  init(_ display: PreviewDisplay, page: SessionView) {
    self.display = display
    self.page = page
    super.init(frame: page.frame)
    page.autoresizingMask = []
    page.wantsLayer = true
    addSubview(page)
  }

  required init?(coder: NSCoder) { nil }

  override func resizeSubviews(withOldSize oldSize: NSSize) {
    fit()
  }

  func fit() {
    guard bounds.width > 0, bounds.height > 0 else { return }
    let (size, scale) = display.fit(bounds.size)
    let width = size.width * scale
    let height = size.height * scale
    page.frame = CGRect(
      x: bounds.midX - width / 2, y: bounds.midY - height / 2, width: width, height: height)
    page.setBoundsSize(size)
    page.layer?.masksToBounds = display.framed
    page.layer?.borderColor = NSColor.systemGray.cgColor
    page.layer?.borderWidth = display.framed ? 1 / scale : 0
    page.needsLayout = true
  }

  func apply() {
    let appearance = display.scheme.map { $0 == "dark" ? NSAppearance.Name.darkAqua : .aqua }
      .flatMap(NSAppearance.init(named:))
    window?.appearance = appearance
    page.appearance = appearance
    fit()
  }
}

private func previewFile(_ file: String) -> URL? {
  let args = CommandLine.arguments
  guard let path = args.drop(while: { $0 != "--host-socket" }).dropFirst().first else { return nil }
  return URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent(file)
}

@MainActor func mountPreview(_ window: ExactWindow, _ view: SessionView) -> Bool {
  guard let url = previewFile("preview.json") else { return false }
  do {
    let display = try JSONDecoder().decode(PreviewDisplay.self, from: Data(contentsOf: url))
    let frame = PreviewFrame(display, page: view)
    window.contentView = frame
    frame.apply()
    return true
  } catch {
    view.presentRefusal("Cannot read preview settings: \(error)")
    return false
  }
}

func previewSites(_ view: SessionView) -> URL? { previewFile("app.sites") }

@MainActor func previewFont(_ view: SessionView) -> Float? {
  (view.superview as? PreviewFrame)?.display.font
}

@MainActor func previewFontChanged(_ view: SessionView) -> Bool {
  guard let frame = view.superview as? PreviewFrame, frame.fontChanged else { return false }
  frame.fontChanged = false
  return true
}

@MainActor func previewPage(_ window: NSWindow) -> SessionView? {
  (window.contentView as? PreviewFrame)?.page
}

@MainActor func previewRequest(_ view: SessionView, _ cmd: [String: Any]) -> [String: Any]? {
  guard let frame = view.superview as? PreviewFrame, let payload = cmd["preview"] else {
    return nil
  }
  if let value = payload as? [String: Any] {
    do {
      let next = try JSONDecoder().decode(
        PreviewDisplay.self, from: JSONSerialization.data(withJSONObject: value))
      guard next != frame.display else { return ["applied": true] }
      frame.fontChanged = next.font != frame.display.font
      frame.display = next
      frame.apply()
      view.layoutSubtreeIfNeeded()
      view.refreshAllAppearances()
      return ["applied": true]
    } catch {
      return ["applied": false, "reason": error.localizedDescription]
    }
  }
  return [
    "applied": true, "width": view.bounds.width, "height": view.bounds.height,
    "dark": view.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua,
    "labels": view.views.values.compactMap { ($0 as? SceneTextView)?.label?.font.pointSize }
      .sorted(),
    "scale": view.frame.width / view.bounds.width,
    "font": previewFont(view) ?? Float(NSFont.systemFontSize),
  ]
}
