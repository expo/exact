import AppKit
import ScreenCaptureKit

final class SessionView: NSView {
  var resizeDuringCapture = false
  var pendingLayout = false

  override func layout() {
    super.layout()
    pendingLayout = false
  }
}

func macImagesPending(_ host: SessionView) -> Bool { false }

extension NSWindow {
  var windowID: Int { windowNumber }
}

@MainActor struct SCShareableContent {
  let windows = NSApp.windows
  static var currentProcess: Self { get async throws { Self() } }
  static func excludingDesktopWindows(_ exclude: Bool, onScreenWindowsOnly: Bool) async throws
    -> Self
  {
    Self()
  }
}

struct SCContentFilter {
  let desktopIndependentWindow: NSWindow
  let contentRect = CGRect(x: 0, y: 0, width: 40.4, height: 0.1)
  let pointPixelScale: Float = 2
}

enum SCScreenshotManager {
  @MainActor static func captureImage(
    contentFilter: SCContentFilter, configuration: SCStreamConfiguration
  ) async throws -> CGImage {
    let window = contentFilter.desktopIndependentWindow
    let host = window.contentView as! SessionView
    precondition(!host.pendingLayout, "layout still pending at capture")
    if host.resizeDuringCapture { window.setContentSize(NSSize(width: 300, height: 200)) }
    return CGContext(
      data: nil, width: configuration.width, height: configuration.height,
      bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    )!.makeImage()!
  }
}

@main struct Probe {
  typealias Message = [String: Any]
  static func failure(_ reason: String) -> Message { ["ok": false, "error": reason] }

  @MainActor static func main() async throws {
    _ = NSApplication.shared
    let window = NSWindow(
      contentRect: NSRect(x: 20, y: 20, width: 240, height: 120), styleMask: [.titled],
      backing: .buffered, defer: false)
    let host = SessionView()
    window.contentView = host
    let url = URL(fileURLWithPath: CommandLine.arguments[1])
    func capture() async -> Bool {
      await Probe().windowSnapshot(host, to: url)["ok"] as! Bool
    }
    let hidden = await capture()
    precondition(!hidden && !FileManager.default.fileExists(atPath: url.path))
    window.orderFront(nil)
    host.needsLayout = true
    host.pendingLayout = true
    let visible = await capture()
    let data = try Data(contentsOf: url)
    let picture = NSBitmapImageRep(data: data)!
    precondition(visible && data.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]))
    precondition(picture.pixelsWide == 81 && picture.pixelsHigh == 1)
    host.resizeDuringCapture = true
    let resized = await capture()
    let retained = try Data(contentsOf: url)
    precondition(!resized && retained == data)
  }

  // CAPTURE
}
