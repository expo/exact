import AppKit

struct PanelScreen {
  let id: CGDirectDisplayID?
  var work: NSRect
}

enum PanelEdge: String {
  case left, right, top, bottom
  case topLeft = "top-left"
  case topRight = "top-right"
  case bottomLeft = "bottom-left"
  case bottomRight = "bottom-right"

  func place(
    on screens: [PanelScreen], display: CGDirectDisplayID?, size: NSSize, inset: CGFloat
  ) -> (display: CGDirectDisplayID?, origin: NSPoint)? {
    guard let target = screens.first(where: { $0.id == display }) ?? screens.first else {
      return nil
    }
    let work = target.work
    let x: CGFloat
    let y: CGFloat
    switch self {
    case .left, .topLeft, .bottomLeft: x = work.minX + inset
    case .right, .topRight, .bottomRight: x = work.maxX - inset - size.width
    case .top, .bottom: x = work.midX - size.width / 2
    }
    switch self {
    case .top, .topLeft, .topRight: y = work.maxY - inset - size.height
    case .bottom, .bottomLeft, .bottomRight: y = work.minY + inset
    case .left, .right: y = work.midY - size.height / 2
    }
    let point = NSPoint(x: x.rounded(), y: y.rounded())
    return (target.id, point)
  }
}
