import UIKit

func hasHoverLook(_ scene: Snapshot, _ id: UInt32) -> Bool {
  guard let row = hoverLook(scene, id) else { return false }
  return row.up == 0 && row.flags & 7 != 0
}

@MainActor func drawHover(_ host: SessionView, _ view: UIView, _ inside: Bool) {
  guard let id = UInt32(exactly: view.tag) else { return }
  let row = inside ? host.snapshot.flatMap { hoverLook($0, id) } : nil
  let colour = row.map {
    host.packedColour($0.bg_light, $0.bg_dark, in: view.traitCollection).cgColor
  }
  let sample = view.gestureRecognizers?.first { $0 is SceneHover } as? SceneHover
  paintHover(
    view.layer, fill: host.independentPaint(id) ?? view.layer, row: row, colour: colour,
    pressed: sample?.pressed ?? 0)
}

@MainActor func hoverPress(_ host: SessionView, _ view: UIView, _ flags: UInt32) {
  guard let sample = view.gestureRecognizers?.first(where: { $0 is SceneHover }) as? SceneHover
  else { return }
  sample.pressed = flags
  if sample.entered { drawHover(host, view, true) }
}
