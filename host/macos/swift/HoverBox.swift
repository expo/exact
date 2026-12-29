import AppKit

/// The box and pointer share a sample when different hover actions need each record.
@MainActor func hoverBox(
  _ host: SessionView, _ id: UInt32, _ run: MacHoverRun?, _ snapshot: Snapshot,
  _ point: NSPoint, _ event: NSEvent?, _ entered: Bool
) -> String {
  guard entered || macHoverPointer else { return "" }
  var box = run?.box(id, snapshot)
  // A layout group has a place in the scene and no view.
  var (at, place) = (id, NSRect?.none)
  while box == nil, let node = snapshot.node(at) {
    let shown = place ?? NSRect(x: 0, y: 0, width: Double(node.width), height: Double(node.height))
    if let view = host.views[at] {
      box = view.convert(shown, to: nil)
    } else {
      place = shown.offsetBy(dx: Double(node.x), dy: Double(node.y))
      guard let parent = UInt32(exactly: snapshot.parent(at)) else { break }
      at = parent
    }
  }
  let shown = box.map { host.pointerRoot.convert($0, from: nil) } ?? .zero
  let bounds = entered ? "\(shown.minX),\(shown.minY),\(shown.width),\(shown.height),0" : ""
  guard macHoverPointer else { return bounds }
  let reset = !entered && event == nil && point == .zero
  let client = reset ? .zero : host.pointerRoot.convert(point, from: nil)
  let view = host.views[id]
  let local =
    view.flatMap { listWindowPoint($0, point) }
    ?? NSPoint(x: client.x - shown.minX, y: client.y - shown.minY)
  let border: ExactScenePaint? = snapshot.row(id, .paint)
  let x = reset ? 0 : local.x - CGFloat(border?.left ?? 0)
  let y = reset ? 0 : local.y - CGFloat(border?.top ?? 0)
  let flags = event.map { macPointerModifiers($0) } ?? 0
  let down = event?.type == .leftMouseDown || event?.type == .leftMouseDragged
  var sample = "\(x),\(y),\(client.x),\(client.y),"
  sample += "\(down ? 0.5 : 0),\(down ? 1 : 0),\(flags)"
  sample += macCharacterRange(view, reset ? nil : point)
  if macPointerTarget { sample += "!\(id)" }
  return bounds + "|" + sample
}
