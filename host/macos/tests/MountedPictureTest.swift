import AppKit

struct ExactSceneNode { var frame: CGRect }

struct Snapshot {
  var frames: [UInt32: CGRect]
  var tree: [UInt32: [UInt32]]
  func node(_ id: UInt32) -> ExactSceneNode? { frames[id].map { ExactSceneNode(frame: $0) } }
  func children(_ id: UInt32) -> [UInt32] { tree[id] ?? [] }
}

struct Grid {
  func snapRect(_ frame: CGRect, origin: CGPoint, in _: NSView) -> CGRect { frame }
}

final class Fill: NSView {
  var color = NSColor.clear
  override var isFlipped: Bool { true }
  override func draw(_: NSRect) {
    color.setFill()
    bounds.fill()
  }
}

@MainActor func macInputWindow(_ host: SessionView) -> NSWindow? { host.window }
@MainActor func macPictureReady(_: NSView) -> Bool { true }
@MainActor func mountedMacView(_ host: SessionView, _ id: UInt32) -> NSView? { host.views[id] }

/// The page (1) has a red background. The column (2) only arranges a green box (3) and, through the
/// row (4), a blue box (5). The button (6) is over the column's corner, but not in it.
@main @MainActor final class SessionView: NSView {
  override var isFlipped: Bool { true }
  var views: [UInt32: NSView] = [:]
  var snapshot: Snapshot? = Snapshot(
    frames: [
      1: CGRect(x: 0, y: 0, width: 100, height: 100),
      2: CGRect(x: 10, y: 20, width: 40, height: 60),
      3: CGRect(x: 15, y: 25, width: 10, height: 10),
      4: CGRect(x: 15, y: 45, width: 30, height: 30),
      5: CGRect(x: 15, y: 45, width: 20, height: 10),
      6: CGRect(x: 40, y: 70, width: 20, height: 20),
    ],
    tree: [1: [2, 6], 2: [3, 4], 4: [5]])

  func placement(_ id: UInt32, in snapshot: Snapshot) -> (
    parent: NSView, frame: CGRect, origin: CGPoint, grid: Grid
  ) { (views[1]!, snapshot.node(id)!.frame, .zero, Grid()) }

  func fill(_ id: UInt32, _ color: NSColor, in parent: NSView) {
    let view = Fill(frame: snapshot!.node(id)!.frame)
    view.color = color
    parent.addSubview(view)
    views[id] = view
  }

  /// The red, green, blue and alpha of a point in a picture, from its top left.
  static func color(_ page: NSBitmapImageRep, _ x: CGFloat, _ y: CGFloat) -> [Int] {
    let scale = CGFloat(page.pixelsWide) / page.size.width
    let color = page.colorAt(x: Int(x * scale), y: Int(y * scale))!.usingColorSpace(.deviceRGB)!
    return [color.redComponent, color.greenComponent, color.blueComponent, color.alphaComponent]
      .map { Int(($0 * 10).rounded()) }
  }

  static func main() {
    let window = NSWindow(
      contentRect: CGRect(x: 0, y: 0, width: 100, height: 100), styleMask: .borderless,
      backing: .buffered, defer: false)
    window.colorSpace = .deviceRGB
    let host = SessionView(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
    window.contentView = host
    host.fill(1, NSColor(deviceRed: 1, green: 0, blue: 0, alpha: 1), in: host)
    let page = host.views[1]!
    host.fill(3, NSColor(deviceRed: 0, green: 1, blue: 0, alpha: 1), in: page)
    host.fill(5, NSColor(deviceRed: 0, green: 0, blue: 1, alpha: 1), in: page)
    host.fill(6, NSColor(deviceRed: 1, green: 1, blue: 1, alpha: 1), in: page)

    let picture = host.mountedPicture(2, in: window)!
    let pixels = picture.pixels()!
    precondition(pixels.size == CGSize(width: 40, height: 60), "\(pixels.size)")
    precondition(color(pixels, 10, 10) == [0, 10, 0, 10], "the first child")
    precondition(color(pixels, 15, 30) == [0, 0, 10, 10], "a child of the row in it")
    precondition(color(pixels, 2, 2)[3] == 0, "the padding is transparent")
    precondition(color(pixels, 35, 55)[3] == 0, "a view beside the column stays out")
    precondition(picture.views == [host.views[3]!, host.views[5]!])
    precondition(host.clipboardPNG(2) != nil)

    let green = host.mountedPicture(3, in: window)!.pixels()!
    precondition(
      green.size == CGSize(width: 10, height: 10) && color(green, 5, 5) == [0, 10, 0, 10])

    host.views[3]!.isHidden = true
    precondition(color(host.mountedPicture(2, in: window)!.pixels()!, 10, 10)[3] == 0, "hidden")
    host.views[5]!.isHidden = true
    precondition(host.mountedPicture(2, in: window) == nil, "nothing to draw")
    page.isHidden = true
    precondition(host.mountedPicture(3, in: window) == nil, "off screen")
  }
}
