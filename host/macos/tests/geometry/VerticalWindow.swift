extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    NSApp.finishLaunching()
    let host = sessionView!
    let sample = "「今日は、ABCを読む。」"
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    for size: CGFloat in [17, 34] {
      let deadline = Date().addingTimeInterval(10)
      func preview() -> SceneTextView? {
        id("preview").flatMap { host.views[$0] as? SceneTextView }
      }
      while preview()?.label?.font.pointSize != size && Date() < deadline {
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
      let runs = host.views[id("runs")!] as! SceneTextView
      precondition(runs.label!.runs.joined != nil && MacParagraph.reader(runs) == nil)
      runs.updateLayer()
      precondition(runs.layer!.contents != nil)
      precondition(host.views[id("empty")!]!.bounds.size == .zero)
      let view = preview()!
      let label = view.label!
      precondition(label.font.pointSize == size)
      precondition(view.isAccessibilityElement() && view.accessibilityRole() == .staticText)
      precondition(view.accessibilityLabel() == sample)
      let layout = VerticalText(view.readerText(label), label.font, 40, 0, 130)
      precondition(view.bounds.size == CGSize(width: layout.extent, height: 130))
      view.updateLayer()
      let image = view.layer!.contents as! CGImage
      let bitmap = NSBitmapImageRep(cgImage: image)
      let width = bitmap.pixelsWide / layout.lines.count
      for start in stride(from: 0, to: bitmap.pixelsWide, by: width) {
        precondition(
          (start..<(start + width)).contains { x in
            (0..<bitmap.pixelsHigh).contains { bitmap.colorAt(x: x, y: $0)!.alphaComponent > 0 }
          })
      }
      let data = bitmap.representation(using: .png, properties: [:])!
      try! data.write(to: URL(fileURLWithPath: "preview-\(Int(size)).png"))
      if size == 17 { precondition(host.performAccessiblePress(id("size")!)) }
    }
  }
}
