import UIKit

@main
@MainActor
struct CustomizationProbe {
  static func main() {
    guard #available(iOS 18.0, *), UIDevice.current.userInterfaceIdiom == .pad else {
      fatalError("requires iPadOS 18")
    }
    let update = CommandLine.arguments.last == "v2"
    let owner = UIViewController()
    let session = SessionView(frame: CGRect(x: 0, y: 0, width: 834, height: 1194))
    owner.view.addSubview(session)
    session.owner = owner
    let scene = Snapshot()
    session.snapshot = scene
    let keys =
      update
      ? ["library", "new", "history", "stats", "search"]
      : ["library", "history", "stats", "search"]
    let labels =
      update
      ? ["Bibliothèque", "Nouveau", "Historique", "Données", "Chercher"]
      : ["Library", "History", "Stats", "Search"]
    let nodes = keys.indices.map { UInt32($0 + (update ? 30 : 3)) }
    scene.all = [1, 10, 2] + nodes
    scene.parents = [1: -1, 10: 1, 2: 1]
    scene.kids = [1: [10, 2], 2: nodes]
    scene.tabBarRow = ExactSceneTabBar(
      node: 2, outlet: 10, selected_index: 0, hidden: 0, accessory: 0,
      item_count: UInt32(nodes.count), adaptive: 1)
    for (index, node) in nodes.enumerated() {
      let key = keys[index]
      scene.parents[node] = 2
      scene.itemRows[node] = ExactSceneTabBarItem(
        node: node, bar: 2, ordinal: UInt32(index), flags: index == 0 ? 1 : key == "search" ? 4 : 0)
      let placement =
        key == "library"
        ? "fixed" : key == "stats" ? "optional" : key == "history" ? "default hideable" : ""
      scene.sideTexts.texts[UInt64(node)] = [
        labels[index], "star", "", "workspace", key, placement,
      ]
      .map { "\($0.utf8.count):\($0)" }.joined()
    }
    session.syncTabBarHost()
    let bar = owner.children.compactMap { $0 as? UITabBarController }.first!
    precondition(bar.mode == .tabSidebar && bar.customizationIdentifier == "workspace")
    let reserved = UISearchTab { _ in UIViewController() }.identifier
    precondition(bar.tabs.last is UISearchTab && bar.tabs.last?.identifier == reserved)
    for (index, key) in keys.dropLast().enumerated() {
      let tab = bar.tabs[index]
      precondition(tab.identifier == "exact.destination.\(key)" && tab.identifier != reserved)
      precondition(tab.allowsHiding == (key == "history") && !tab.isHiddenByDefault)
      precondition(
        tab.preferredPlacement
          == (key == "library" ? .fixed : key == "stats" ? .optional : .default))
    }
    let stats = bar.tabs[keys.firstIndex(of: "stats")!]
    let history = bar.tabs[keys.firstIndex(of: "history")!]
    history.isHidden = true
    let a = keys.firstIndex(of: "stats")!
    let b = keys.firstIndex(of: "history")!
    let moved = nodes[a] + 100
    scene.kids[2]![b] = moved
    scene.kids[2]![a] = nodes[b]
    scene.parents[moved] = 2
    scene.itemRows[moved] = ExactSceneTabBarItem(node: moved, bar: 2, ordinal: UInt32(b), flags: 0)
    scene.sideTexts.texts[UInt64(moved)] = scene.sideTexts.texts[UInt64(nodes[a])]
    scene.itemRows[nodes[b]]!.ordinal = UInt32(a)
    session.syncTabBarHost()
    precondition(bar.tabs[b] === stats && bar.tabs[a] === history && history.isHidden)
    precondition(bar.tabs.first?.preferredPlacement == .fixed)
    print("CUSTOMIZATION_PASSED")
  }
}
