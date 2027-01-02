import AppKit

final class InkPad: NSView {
  weak var ink: Ink?
  private var penOnly = false
  private var active: InkStroke?
  private var points: [InkPoint] = []
  override var isFlipped: Bool { true }

  func configure(_ style: InkStroke, _ pencilOnly: Bool) {
    penOnly = pencilOnly
  }

  func reload() {
    active = nil
    points.removeAll()
    needsDisplay = true
  }

  override func viewDidMoveToWindow() {
    super.viewDidMoveToWindow()
    if window == nil { reload() }
  }

  override func mouseDown(with event: NSEvent) {
    guard let ink, !penOnly || event.subtype == .tabletPoint, !bounds.isEmpty else { return }
    active = ink.style
    points = []
    mouseDragged(with: event)
    ink.begin()
  }

  override func mouseDragged(with event: NSEvent) {
    guard active != nil, !bounds.isEmpty else { return }
    let point = InkPoint(convert(event.locationInWindow, from: nil), in: bounds.size)
    if points.last != point {
      points.append(point)
      needsDisplay = true
    }
  }

  override func mouseUp(with event: NSEvent) {
    guard let active else { return }
    mouseDragged(with: event)
    self.active = nil
    ink?.finish(points, style: active)
    points = []
  }

  override func draw(_ dirtyRect: NSRect) {
    guard let ink else { return }
    for stroke in ink.strokes { paint(stroke, stroke.points) }
    if let active { paint(active, points) }
  }

  private func paint(_ style: InkStroke, _ samples: [InkPoint]) {
    guard let first = samples.first else { return }
    let rgb = style.rgb
    NSColor(
      srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
      blue: CGFloat(rgb & 255) / 255,
      alpha: style.tool == .marker ? 0.4 : style.tool == .pencil ? 0.75 : 1
    ).set()
    let path = NSBezierPath()
    path.lineWidth = max(0.1, style.width)
    path.lineCapStyle = .round
    path.lineJoinStyle = .round
    path.move(to: first.position(in: bounds.size))
    for point in samples { path.line(to: point.position(in: bounds.size)) }
    path.stroke()
  }
}
