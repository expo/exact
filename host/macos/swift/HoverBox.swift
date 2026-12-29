import AppKit

/// The numbers of a `HoverEvent`: the box of an element from the viewport, and no pen. An inline
/// element has a box in each line.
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
  let client = host.pointerRoot.convert(point, from: nil)
  let flags = event.map { macPointerModifiers($0) } ?? 0
  let down = event?.type == .leftMouseDown
  var sample = "\(client.x - shown.minX),\(client.y - shown.minY),\(client.x),\(client.y),"
  sample += "\(down ? 0.5 : 0),\(down ? 1 : 0),\(flags)"
  sample += macCharacterRange(host.views[id], point)
  if macPointerMovement, let event, event.type == .mouseMoved {
    sample += ";\(event.deltaX),\(event.deltaY)"
  }
  if macPointerTarget { sample += "!\(id)" }
  return bounds + "|" + sample
}
