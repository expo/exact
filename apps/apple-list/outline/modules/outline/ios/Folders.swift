import ExactAppModules
import ExactModules
import Foundation

final class OutlineModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [FolderOutline.tag: FolderOutline.factory { _, events in FolderOutline(events: events) }]
  }
}

final class FolderRow: NSObject {
  let folder: Folder
  let children: [FolderRow]

  private init(_ folder: Folder, _ children: [FolderRow]) {
    self.folder = folder
    self.children = children
  }

  static func roots(_ props: LocalOutline_FolderOutline.Props) throws -> [FolderRow] {
    let items = props.items
    guard items.count <= 32, props.expanded.count <= 32 else {
      throw ModuleCallError.declaredRefusal(reason: "Use at most 32 folders and 32 expanded IDs.")
    }
    let ids = Set(items.map(\.id))
    guard !ids.contains(""), ids.count == items.count else {
      throw ModuleCallError.declaredRefusal(reason: "Give each folder a unique, nonempty ID.")
    }
    let groups = Dictionary(grouping: items, by: \.parent)
    // Each ID has one parent, so a cycle cannot be reached from a root.
    var reached = 0
    func children(of id: String) -> [FolderRow] {
      (groups[id] ?? []).map {
        reached += 1
        return FolderRow($0, children(of: $0.id))
      }
    }
    let roots = children(of: "")
    guard reached == items.count else {
      throw ModuleCallError.declaredRefusal(reason: "Give each folder a path to an empty parent.")
    }
    return roots
  }
}
