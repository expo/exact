import UIKit

let groupedSeparatorEnd: CGFloat = 20

func suppressLayerActions(_ layer: CALayer) {}

enum SceneTable { case site }
enum SceneFlag { static let layoutRtl: UInt32 = 1 }
enum SceneState { static let hidden: UInt32 = 1 }

struct ExactSceneSite {
  let grouped_edges: UInt32
}

struct ExactSceneNode {
  let node: UInt32
  var flags: UInt32 = 0
  var frame: CGRect
}

final class Snapshot {
  var rows: [UInt32] = [2, 3, 4]
  var marks: [UInt32: UInt32] = [2: 1, 3: 1, 4: 1]
  var nodes: [UInt32: ExactSceneNode] = [:]
  func children(_ id: UInt32) -> [UInt32] {
    switch id {
    case 1: return rows
    case 2: return [5]
    case 3: return [6, 7]
    default: return []
    }
  }
  func node(_ id: UInt32) -> ExactSceneNode? { nodes[id] }
  var symbol: UInt32? = 6
  func row<T>(_ id: UInt32, _ table: SceneTable) -> T? {
    marks[id].map(ExactSceneSite.init) as? T
  }
  func parent(_ id: UInt32) -> Int64 { 1 }
  func pixelRect(_ rect: CGRect, in parent: Int64) -> CGRect {
    precondition(parent == 1)
    return rect
  }
}

func isSymbolSource(_ snapshot: Snapshot, _ id: UInt32) -> Bool {
  id == snapshot.symbol
}

final class SessionView: UIView {
  let groupedLines = GroupedLines()
  var layers: [UInt32: CALayer] = [:]
  var views: [UInt32: UIView] = [:]
  var hiddenRow: UInt32?
  func accessState(_ id: UInt32) -> UInt32 { id == hiddenRow ? SceneState.hidden : 0 }
  func placement(_ id: UInt32) -> (UIView, CGRect)? { nil }
}

@main struct Probe {
  @MainActor static func main() {
    let scene = Snapshot()
    let host = SessionView()
    let card = UIView(frame: CGRect(x: 0, y: 0, width: 362, height: 159))
    host.views[1] = card
    let painter = host.groupedLines
    for id in scene.rows {
      scene.nodes[id] = ExactSceneNode(
        node: id,
        frame: CGRect(x: 0, y: 53 * Int(id - 2), width: 362, height: 53))
    }
    scene.nodes[5] = ExactSceneNode(
      node: 5, frame: CGRect(x: 20, y: 16, width: 322, height: 21))
    scene.nodes[6] = ExactSceneNode(
      node: 6, frame: CGRect(x: 20, y: 16, width: 24, height: 21))
    scene.nodes[7] = ExactSceneNode(
      node: 7, frame: CGRect(x: 60, y: 16, width: 282, height: 21))
    painter.apply(host, scene, [1, 2, 3, 4], [])
    let shape = card.layer.sublayers!.first as! CAShapeLayer
    @MainActor func check(_ a: Range<Int>?, _ b: Range<Int>?) {
      let path = shape.path!
      for y in [51, 52, 53, 104, 105, 106, 158] {
        for x in 0..<362 {
          let expected = (y == 52 && a?.contains(x) == true) || (y == 105 && b?.contains(x) == true)
          precondition(path.contains(CGPoint(x: CGFloat(x) + 0.5, y: CGFloat(y) + 0.5)) == expected)
        }
      }
    }
    check(20..<342, 60..<342)
    let original = shape.path
    painter.apply(host, scene, [99], [98])
    precondition(shape.path === original)
    scene.symbol = nil
    painter.apply(host, scene, [6], [1, 3])
    check(20..<342, 20..<342)
    scene.symbol = 6
    scene.nodes[3]?.flags = SceneFlag.layoutRtl
    scene.nodes[7]?.frame.origin.x = 20
    painter.apply(host, scene, [7], [1, 3])
    check(20..<342, 20..<302)
    scene.marks[3] = 3
    painter.apply(host, scene, [3], [])
    check(nil, 20..<302)
    scene.marks[3] = 5
    painter.apply(host, scene, [3], [])
    check(20..<342, nil)
    scene.marks[3] = 1
    host.hiddenRow = 3
    painter.apply(host, scene, [3], [])
    check(20..<342, nil)
    host.hiddenRow = nil
    let fill = CALayer()
    fill.bounds = card.bounds
    host.layers[1] = fill
    for style in [UIUserInterfaceStyle.dark, .light] {
      card.overrideUserInterfaceStyle = style
      paintGroupedLines(host, 1)
      precondition(shape.superlayer === fill)
      precondition(
        shape.fillColor == UIColor.separator.resolvedColor(with: card.traitCollection).cgColor)
    }
    scene.rows = [2]
    painter.apply(host, scene, [1], [])
    precondition(shape.superlayer == nil)
    scene.rows = [2, 3]
    painter.apply(host, scene, [2, 3], [1])
    precondition(fill.sublayers?.count == 1)
    painter.retire(1, false)
    precondition(fill.sublayers?.isEmpty != false)
    scene.marks = [:]
    painter.apply(host, scene, [1, 2, 3], [])
    precondition(fill.sublayers?.isEmpty != false)
    print("grouped rows passed")
  }
}
