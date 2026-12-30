import UIKit

/// A paragraph hosts the recognizer for all its inline elements. Each crossing belongs to
/// the element's own padding box in the line under the pointer.
@MainActor func hoverPointer(
  _ host: SessionView, _ view: UIView, _ sample: UIHoverGestureRecognizer,
  _ region: @autoclosure () -> CGRect?,
  _ box: String
) -> String {
  guard sample.state != .cancelled, let owner = sample.view, let id = UInt32(exactly: view.tag)
  else { return box }
  let point = sample.location(in: owner)
  let client = sample.location(in: owner.window === host.window ? host : nil)
  guard point.x.isFinite, point.y.isFinite, client.x.isFinite, client.y.isFinite else { return box }
  let edge: ExactScenePaint? = host.snapshot?.row(id, .paint)
  let part = region()
  let origin = part?.origin ?? owner.bounds.origin
  let paragraph = hoverParagraph(owner)
  var left = CGFloat(edge?.left ?? 0)
  if left > 0, let part, let label = paragraph as? UILabel,
    !inlineLeftBorder(label, id, owner.convert(part, to: label))
  {
    left = 0
  }
  let x = point.x - origin.x - left
  let y = point.y - origin.y - CGFloat(edge?.top ?? 0)
  var flags = 0
  for (bit, key) in [UIKeyModifierFlags.shift, .control, .alternate, .command].enumerated()
  where sample.modifierFlags.contains(key) { flags |= 1 << bit }
  if #available(iOS 16.1, *), sample.zOffset > 0 { flags |= 32 }
  if sample.modifierFlags.contains(.alphaShift) { flags |= 64 }
  let buttons = sample.buttonMask.rawValue & 0xffff
  let pressure = buttons == 0 ? 0 : 0.5
  let position = "\(x),\(y),\(client.x),\(client.y)"
  let character =
    part?.contains(point) == false
    ? "" : characterRange(paragraph, owner.convert(point, to: paragraph))
  return "\(box)|\(position),\(pressure),\(buttons),\(flags)" + character
}

@MainActor private func characterRange(_: some UIView, _: CGPoint) -> String { "" }
@MainActor private func hoverParagraph<T: UIView>(_ view: T) -> UIView { view }
@MainActor private func inlineLeftBorder(_: some UIView, _: UInt32, _: CGRect) -> Bool { true }
