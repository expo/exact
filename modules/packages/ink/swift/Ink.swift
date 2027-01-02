import ExactAppModules
import Foundation

#if os(iOS)
  import UIKit
#endif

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

private func inkColor(_ value: String?) -> String {
  guard let value, value.utf8.count == 7, value.first == "#",
    value.dropFirst().allSatisfy({ $0.isHexDigit })
  else { return "#000000" }
  return value
}

extension InkStroke {
  var rgb: UInt32 {
    return UInt32(color.dropFirst(), radix: 16) ?? 0
  }
}

final class Ink: ExactInk_InkCanvas {
  private let pad = InkPad()
  private var previous: Props?
  private(set) var strokes: [InkStroke] = []
  private(set) var style = InkStroke(points: [], color: "#000000", width: 3, tool: .pen)
  override var view: ExactNativeView { pad }
  #if os(iOS)
    override var contentScrollView: UIScrollView? { nil }
  #endif

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    pad.ink = self
  }

  override func update(_ props: Props) throws {
    let old = previous
    previous = props
    style = InkStroke(
      points: [], color: inkColor(props.inkColor),
      width: max(0.1, props.inkWidth ?? 3), tool: props.tool ?? .pen)
    pad.configure(style, props.drawingPolicy == .pencilOnly)
    // A command can arrive before the app echoes the last drawing event.
    var next = strokes
    if old?.strokes != props.strokes {
      next = props.strokes.compactMap { stroke in
        guard !stroke.points.isEmpty else { return nil }
        return InkStroke(
          points: stroke.points, color: inkColor(stroke.color), width: stroke.width,
          tool: stroke.tool)
      }
    }
    var edited = false
    if let old {
      if old.clearVersion != props.clearVersion {
        next = []
        edited = true
      }
      if old.undoVersion != props.undoVersion {
        _ = next.popLast()
        edited = true
      }
      if old.recolorVersion != props.recolorVersion {
        next = next.map {
          InkStroke(points: $0.points, color: style.color, width: $0.width, tool: $0.tool)
        }
        edited = true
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
