import UIKit

/// The description of an element, the names that Voice Control takes for it, and where a touch
/// of VoiceOver starts in it: a share of the width and an offset, then the same of the height.
func accessAdvice(_ scene: Snapshot, _ id: UInt32) -> (
  hint: String?, names: [String]?, point: [CGFloat]?
) {
  let row = stringBytes {
    exact_snapshot_side_text(scene.raw, SceneTable.advisorytitle.rawValue, UInt64(id), $0)
  }
  let parts = row.split(separator: "\u{1}", omittingEmptySubsequences: false)
  let names = parts.dropFirst().first?.split(separator: "\n").compactMap(\.removingPercentEncoding)
  let point = parts.dropFirst(2).first?.split(separator: " ").compactMap { Double($0) }
  return (
    parts[0].isEmpty ? nil : String(parts[0]), names,
    point.flatMap { $0.count == 4 ? $0.map { CGFloat($0) } : nil }
  )
}

@MainActor func applyAccessAdvice(_ view: NSObject, _ node: ExactSceneNode, _ scene: Snapshot) {
  let (hint, names, point) = accessAdvice(scene, node.node)
  if node.kind != SceneKind.nativeview.rawValue { view.accessibilityHint = hint }
  view.accessibilityUserInputLabels = names
  placeTouch(view, point)
}

@MainActor func clearAccessOptions(_ view: NSObject) {
  view.accessibilityUserInputLabels = nil
  placeTouch(view, nil)
}

/// UIKit asks for the point when VoiceOver acts, so it follows a scroll and a new size.
@MainActor private func placeTouch(_ view: NSObject, _ point: [CGFloat]?) {
  guard #available(iOS 17, *) else { return }
  view.accessibilityActivationPointBlock = point.map { point in
    { [weak view] in
      let frame = view?.accessibilityFrame ?? .zero
      return CGPoint(
        x: frame.minX + frame.width * point[0] + point[1],
        y: frame.minY + frame.height * point[2] + point[3])
    }
  }
}
