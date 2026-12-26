import UIKit

/// The description of an element, the names that Voice Control takes for it, where a touch of
/// VoiceOver starts in it, and the value of a button. The point is a share of the width and an
/// offset, then the same of the height.
func accessAdvice(_ scene: Snapshot, _ id: UInt32) -> (
  hint: String?, names: [String]?, point: [CGFloat]?, value: String?
) {
  let row = stringBytes {
    exact_snapshot_side_text(scene.raw, SceneTable.advisorytitle.rawValue, UInt64(id), $0)
  }
  let parts = row.split(separator: "\u{1}", maxSplits: 3, omittingEmptySubsequences: false)
  let names = parts.dropFirst().first?.split(separator: "\n").compactMap(\.removingPercentEncoding)
  let point = parts.dropFirst(2).first?.split(separator: " ").compactMap { Double($0) }
  return (
    parts[0].isEmpty ? nil : String(parts[0]), names,
    point.flatMap { $0.count == 4 ? $0.map { CGFloat($0) } : nil },
    parts.dropFirst(3).first.map(String.init)
  )
}

@MainActor func applyAccessAdvice(_ view: NSObject, _ node: ExactSceneNode, _ scene: Snapshot) {
  let (hint, names, point, value) = accessAdvice(scene, node.node)
  if node.kind != SceneKind.nativeview.rawValue { view.accessibilityHint = hint }
  view.accessibilityUserInputLabels = names
  placeTouch(view, point)
  // Any other element keeps the value that its control gives it.
  if let value, (view as? UIButton)?.configuration?.showsActivityIndicator != true {
    view.accessibilityValue = value.isEmpty ? nil : value
  }
}

/// The value that a button has again when its spinner stops.
@MainActor func authoredValue(_ host: SessionView, _ button: UIButton) -> String? {
  host.snapshot.flatMap { accessAdvice($0, UInt32(button.tag)).value }
    .flatMap { $0.isEmpty ? nil : $0 }
}

@MainActor func clearAccessOptions(_ view: NSObject) {
  view.accessibilityUserInputLabels = nil
  view.accessibilityValue = nil
  placeTouch(view, nil)
}

/// Where a touch starts in a control that otherwise places it itself.
@MainActor func authoredTouch(_ view: UIView) -> CGPoint? {
  guard #available(iOS 17, *) else { return nil }
  return view.accessibilityActivationPointBlock?()
}

@MainActor @inline(__always) private func firstLine<T: NSObject>(_: T) -> CGRect? { nil }

/// UIKit asks for the point when VoiceOver acts, so it follows a scroll and a new size.
@MainActor private func placeTouch(_ view: NSObject, _ point: [CGFloat]?) {
  guard #available(iOS 17, *) else { return }
  view.accessibilityActivationPointBlock = point.map { point in
    { [weak view] in
      let frame = view.flatMap { firstLine($0) ?? $0.accessibilityFrame } ?? .zero
      return CGPoint(
        x: frame.minX + frame.width * point[0] + point[1],
        y: frame.minY + frame.height * point[2] + point[3])
    }
  }
}
