import AppKit

struct ExactSceneNode {
  let node: UInt32 = 1
  let generation: UInt32 = 1
}
class SceneBoxView: NSView {
  struct Target { var touch: UInt32 = 0 }
  let pointerTarget = Target()
}

func mouse(_ type: NSEvent.EventType, _ point: NSPoint, _ time: Double) -> NSEvent {
  NSEvent.mouseEvent(
    with: type, location: point, modifierFlags: [], timestamp: time, windowNumber: 0,
    context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
}

MainActor.assumeIsolated {
  // Page left, right, up and down, with AppKit's window y increasing upwards.
  let drags = [
    NSPoint(x: 25, y: 0), NSPoint(x: -25, y: 0), NSPoint(x: 0, y: -25), NSPoint(x: 0, y: 25),
  ]
  let policies: [UInt32] = [
    1, 257, 258, 2, 513, 769, 770, 514, 515, 771, 768, 512, 3, 259, 256, 0,
  ]
  for (open, policy) in policies.enumerated() {
    precondition(policy.panStartLength == 0)
    for (index, drag) in drags.enumerated() {
      let contact = Contact(nil, ExactSceneNode(), mouse(.leftMouseDown, .zero, 0))
      contact.canDrag = true
      contact.touch = policy | 4 | (Float(20).bitPattern << 1)
      let back = NSPoint(x: -drag.x, y: -drag.y)
      contact.record(mouse(.leftMouseDragged, NSPoint(x: back.x / 10, y: back.y / 10), 0.01))
      precondition(!contact.dragged)
      let kept = policy == 0 || open & (1 << index) == 0
      contact.record(mouse(.leftMouseDragged, drag, 0.05))
      precondition(contact.panning == kept, "policy \(policy), drag \(drag)")
      contact.record(mouse(.leftMouseDragged, back, 0.08))
      precondition(contact.panning == kept, "ownership changed on reversal")
    }
  }
}
