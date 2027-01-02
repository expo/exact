import ExactAppModules
import Foundation

final class ExactInkModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Ink.tag: Ink.factory { _, events in Ink(events: events) }]
  }
}

extension InkPoint {
  init(_ point: CGPoint, in size: CGSize) {
    self.init(x: min(1, max(0, point.x / size.width)), y: min(1, max(0, point.y / size.height)))
  }

  func position(in size: CGSize) -> CGPoint {
    CGPoint(x: x * size.width, y: y * size.height)
  }
}

extension InkStroke {
  var rgb: UInt32 {
    guard color.count == 7, color.first == "#" else { return 0 }
    return UInt32(color.dropFirst(), radix: 16) ?? 0
  }
}

final class Ink: ExactInk_InkCanvas {
  private let pad = InkPad()
  private var previous: Props?
  private(set) var strokes: [InkStroke] = []
  private(set) var style = InkStroke(points: [], color: "#000000", width: 3, tool: .pen)
  override var view: ExactNativeView { pad }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    pad.ink = self
  }

  override func update(_ props: Props) throws {
    let old = previous
    previous = props
    style = InkStroke(
      points: [], color: props.inkColor ?? "#000000",
      width: max(0.1, props.inkWidth ?? 3), tool: props.tool ?? .pen)
    pad.configure(style, props.drawingPolicy == .pencilOnly)
    var next = props.strokes
    var edited = false
    if let old {
      edited = true
      if old.clearVersion != props.clearVersion {
        next = []
      } else if old.undoVersion != props.undoVersion {
        _ = next.popLast()
      } else if old.recolorVersion != props.recolorVersion {
        next = next.map {
          InkStroke(points: $0.points, color: style.color, width: $0.width, tool: $0.tool)
        }
      } else {
        edited = false
      }
    }
    if edited || strokes != next {
      strokes = next
      pad.reload()
    }
    if edited { try emitEdited(drawing) }
  }

  private var drawing: InkDrawing {
    InkDrawing(strokes: strokes, count: Int64(strokes.count))
  }

  func begin() {
    try? emitStrokeBegan(Int64(strokes.count))
  }

  func finish(_ points: [InkPoint], style: InkStroke) {
    guard !points.isEmpty else { return }
    strokes.append(
      InkStroke(points: points, color: style.color, width: style.width, tool: style.tool))
    try? emitStrokeEnded(drawing)
  }

  override func destroy() {
    pad.ink = nil
  }
}
