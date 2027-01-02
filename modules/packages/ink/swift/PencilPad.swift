import PencilKit
import UIKit

extension InkStroke {
  fileprivate var pen: PKInkingTool {
    let value = rgb
    let color = UIColor(
      red: CGFloat(value >> 16) / 255, green: CGFloat((value >> 8) & 255) / 255,
      blue: CGFloat(value & 255) / 255, alpha: 1)
    return PKInkingTool(
      tool == .marker ? .marker : tool == .pencil ? .pencil : .pen,
      color: color, width: max(0.1, width))
  }

  fileprivate func stroke(in size: CGSize) -> PKStroke? {
    guard !points.isEmpty else { return nil }
    let diameter = max(0.1, width)
    let samples = points.enumerated().map { index, sample in
      PKStrokePoint(
        location: sample.position(in: size), timeOffset: Double(index) / 120,
        size: CGSize(width: diameter, height: diameter), opacity: 1,
        force: 1, azimuth: 0, altitude: .pi / 2)
    }
    return PKStroke(ink: pen.ink, path: PKStrokePath(controlPoints: samples, creationDate: Date()))
  }
}

// PKCanvasView forwards drawing callbacks to its delegate. Acting as its own
// delegate would send the first touch back to the canvas recursively.
private final class DrawingDelegate: NSObject, PKCanvasViewDelegate {
  func canvasViewDidBeginUsingTool(_ canvasView: PKCanvasView) {
    (canvasView as? InkPad)?.begin()
  }

  func canvasViewDidEndUsingTool(_ canvasView: PKCanvasView) {
    (canvasView as? InkPad)?.end()
  }

  func canvasViewDrawingDidChange(_ canvasView: PKCanvasView) {
    (canvasView as? InkPad)?.commit()
  }
}

final class InkPad: PKCanvasView {
  private let listener = DrawingDelegate()
  weak var ink: Ink? {
    didSet {
      delegate = ink == nil ? nil : listener
      isScrollEnabled = false
      isOpaque = false
      backgroundColor = .clear
    }
  }
  private var rendered = CGSize.zero
  private var gestures: [(began: Date, style: InkStroke)] = []
  private var active = false

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil {
      commit()
      reload()
    }
  }

  func configure(_ style: InkStroke, _ pencilOnly: Bool) {
    let policy: PKCanvasViewDrawingPolicy = pencilOnly ? .pencilOnly : .anyInput
    if drawingPolicy != policy { drawingPolicy = policy }
    if let current = tool as? PKInkingTool, current == style.pen { return }
    tool = style.pen
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    func clear(_ view: UIView) {
      if view.isOpaque { view.isOpaque = false }
      if view.backgroundColor != .clear { view.backgroundColor = .clear }
      for child in view.subviews { clear(child) }
    }
    clear(self)
    if rendered != bounds.size { reload() }
  }

  func reload() {
    active = false
    gestures.removeAll()
    rendered = bounds.size
    guard let ink, !bounds.isEmpty else { return }
    drawing = PKDrawing(strokes: ink.strokes.compactMap { $0.stroke(in: rendered) })
  }

  fileprivate func begin() {
    commit()
    guard let ink else { return }
    active = true
    gestures.append((Date(), ink.style))
    ink.begin()
  }

  fileprivate func end() {
    guard active else { return }
    active = false
    if drawingGestureRecognizer.state == .cancelled { gestures.removeLast() }
    commit()
  }

  // One drawing change can finish several gestures, even after the next tool begins.
  fileprivate func commit() {
    guard let ink, !gestures.isEmpty, rendered.width > 0, rendered.height > 0 else { return }
    var additions = drawing.strokes.dropFirst(ink.strokes.count)
    while let stroke = additions.popFirst() {
      // An empty gesture leaves no path. Keep one style for each remaining stroke.
      let candidates = gestures.prefix(max(0, gestures.count - additions.count))
      let index = candidates.lastIndex { $0.began <= stroke.path.creationDate } ?? 0
      guard index < gestures.count - (active ? 1 : 0) else { return }
      let style = gestures[index].style
      gestures.removeFirst(index + 1)
      let points = stroke.path.map {
        InkPoint($0.location.applying(stroke.transform), in: rendered)
      }
      ink.finish(points, style: style)
    }
  }
}
