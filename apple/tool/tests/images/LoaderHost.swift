import UIKit

// The shared registry needs these types to compile its other hooks.
enum ScreenController {}
enum Revision {}
enum SceneKind: UInt32 { case image }
enum SceneFlag {
  static let pressable: UInt32 = 1
  static let scrolls: UInt32 = 2
  static let fieldMultiline: UInt32 = 4
}
enum ExactSceneNode {
  var kind: UInt32 { switch self {} }
}
enum ExactSceneEntry {}
enum Snapshot {
  func subtree(_: [UInt32]) -> [UInt32] { switch self {} }
  func text(_: UInt32) -> String { switch self {} }
}
enum SessionView {
  var snapshot: Snapshot? { switch self {} }
  func platformFont(_: UInt32) -> UIFont { UIFont.preferredFont(forTextStyle: .body) }
}
