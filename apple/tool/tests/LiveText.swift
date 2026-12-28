import AppKit
import VisionKit

typealias ExactNativeView = NSView

@main
struct LiveTextTest {
  @MainActor static func main() async throws {
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: CGRect(x: 0, y: 0, width: 400, height: 400),
      styleMask: [.borderless], backing: .buffered, defer: false)
    let page = PageView(frame: window.contentView!.bounds)
    window.contentView!.addSubview(page)
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    let image = NSImage(size: CGSize(width: 800, height: 400))
    image.lockFocus()
    NSColor.white.setFill()
    NSRect(origin: .zero, size: image.size).fill()
    ("Printed Page" as NSString).draw(
      at: CGPoint(x: 40, y: 160),
      withAttributes: [.font: NSFont.systemFont(ofSize: 68), .foregroundColor: NSColor.black])
    image.unlockFocus()
    let root = URL(fileURLWithPath: CommandLine.arguments[1]).appendingPathComponent(
      "Library/Application Support/test.reader/data")
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    try image.tiffRepresentation!.write(to: root.appendingPathComponent("page.tiff"))
    page.show("app:/data/page.tiff")
    await page.work!.value
    func check(_ frame: CGRect) {
      page.layoutSubtreeIfNeeded()
      precondition(page.picture.image != nil)
      precondition(page.picture.frame == frame)
      precondition(page.selection.frame == frame)
      precondition(page.contentsRect(for: page.selection) == page.selection.bounds)
    }
    check(CGRect(x: 0, y: 100, width: 400, height: 200))
    page.frame.size = CGSize(width: 600, height: 200)
    check(CGRect(x: 100, y: 0, width: 400, height: 200))
    if ImageAnalyzer.isSupported {
      precondition(page.selection.analysis?.hasResults(for: .text) == true)
      precondition(page.selection.preferredInteractionTypes == .textSelection)
    }
    page.show("app:/data/missing")
    precondition(page.selection.analysis == nil && page.picture.image == nil)
    if ImageAnalyzer.isSupported {
      page.show("app:/data/page.tiff")
      page.beforeDelivery = { [weak page] in page?.show("app:/data/missing") }
      let pending = page.work!
      await pending.value
      precondition(pending.isCancelled && page.selection.analysis == nil)
    }
    let missing = page.work!
    page.show("app:/data/page.tiff")
    precondition(missing.isCancelled)
    let retired = page.work!
    page.show("")
    await retired.value
    precondition(retired.isCancelled && page.selection.analysis == nil && page.picture.image == nil)
  }
}
