import Foundation
import ObjectiveC

/// The current mounts, in list order. A recycled view can already speak for a different key.
private struct ListMount: Equatable {
  let id, generation: UInt32

  init(_ node: ExactSceneNode) {
    id = node.node
    generation = node.generation
  }

  func matches(_ scene: Snapshot) -> Bool { scene.node(id)?.generation == generation }
}

@MainActor final class ListActionRows {
  private static let key = unsafeBitCast(ListActionRows.self, to: UnsafeRawPointer.self)
  private var lists = Set<UInt32>()
  private struct Binding: Equatable {
    let session: UInt64
    let generation: UInt32
    let list, menu, row: ListMount
  }
  private var elements: [ObjectIdentifier: (ListElement, Binding)] = [:]
  private var focus: (binding: Binding, rows: [ListMount], modal: UInt32?, presentation: UInt64)?

  static func held(_ host: SessionView) -> ListActionRows? {
    objc_getAssociatedObject(host, key) as? ListActionRows
  }

  static func refresh(_ host: SessionView, _ revision: Revision?) {
    guard let scene = host.snapshot else { return }
    let added = revision?.context_menus.map(\.node) ?? []
    let current = held(host)
    guard current != nil || !added.isEmpty else { return }
    let actions = current ?? ListActionRows()
    if current == nil {
      objc_setAssociatedObject(host, key, actions, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    actions.lists.formUnion(added)
    actions.apply(host, scene)
  }

  private func rows(_ list: UInt32, _ scene: Snapshot) -> [ListMount] {
    scene.children(list).compactMap { wrapper in
      guard let id = scene.firstChild(wrapper), let row = scene.node(id),
        row.flags & SceneFlag.nativeContextMenu != 0
      else { return nil }
      return ListMount(row)
    }
  }

  private func apply(_ host: SessionView, _ scene: Snapshot) {
    var next: [ObjectIdentifier: (ListElement, Binding)] = [:]
    for id in lists {
      guard scene.role(id) == .list, let node = scene.node(id),
        let menu: ExactSceneContextMenu = scene.row(id, .contextmenu)
      else {
        lists.remove(id)
        continue
      }
      guard let root = scene.node(menu.target) else { continue }
      let buttons = listButtons(host, scene, menu.target)
      guard !buttons.isEmpty else { continue }
      for row in rows(id, scene) where listRowAvailable(host, scene, row.id) {
        let binding = Binding(
          session: scene.header.session, generation: scene.header.generation,
          list: ListMount(node), menu: ListMount(root), row: row)
        // VoiceOver can retain the actions it is reading through several scene changes.
        var actions: [ElementAction]?
        for element in listElements(host, scene, row.id) {
          let key = ObjectIdentifier(element)
          next[key] = (element, binding)
          if elements[key]?.1 == binding,
            elementActions(.list, on: element).elementsEqual(
              buttons,
              by: {
                $0.button == $1.0.node && $0.generation == $1.0.generation && $0.name == $1.1
              })
          {
            continue
          }
          if actions == nil {
            actions = buttons.map { button, name in
              let command = ListMount(button)
              let action = listAction(name) { [weak host, weak self] in
                guard let host, let self else { return false }
                return self.invoke(host, binding, command, name)
              }
              action.button = command.id
              action.generation = command.generation
              return action
            }
          }
          setElementActions(.list, actions ?? [], on: element)
        }
      }
    }
    for (key, pair) in elements where next[key] == nil {
      setElementActions(.list, [], on: pair.0)
    }
    elements = next
  }

  private func invoke(_ host: SessionView, _ binding: Binding, _ command: ListMount, _ name: String)
    -> Bool
  {
    guard let scene = host.snapshot, binding.session == scene.header.session,
      binding.generation == scene.header.generation, binding.list.matches(scene),
      binding.menu.matches(scene), command.matches(scene),
      listRowAvailable(host, scene, binding.row.id),
      let menu: ExactSceneContextMenu = scene.row(binding.list.id, .contextmenu),
      menu.target == binding.menu.id,
      listButtons(host, scene, menu.target).contains(where: {
        $0.0.node == command.id && $0.1 == name
      })
    else { return false }
    let order = rows(binding.list.id, scene)
    guard let index = order.firstIndex(of: binding.row) else { return false }
    // A selection can remove several neighbours in the same edit.
    let candidates = Array(order[index...]) + order[..<index].reversed()
    focus = (binding, candidates, listModal(host), listPresentation(host))
    guard pressListAction(host, scene, binding.row.id, command.id) else {
      focus = nil
      return false
    }
    return true
  }

  var waiting: Bool { focus != nil }

  func settle(_ host: SessionView) {
    guard let pending = focus, let scene = host.snapshot else { return }
    guard listModal(host) == pending.modal else { return }
    focus = nil
    guard pending.binding.session == scene.header.session,
      pending.binding.generation == scene.header.generation,
      pending.binding.list.matches(scene),
      let target = pending.rows.first(where: {
        $0.matches(scene) && listRowAvailable(host, scene, $0.id)
      }),
      // The alert can close before the worker finishes the turn that presented it.
      listPresentation(host) != pending.presentation || target != pending.rows.first
    else { return }
    suggestListRow(host, scene, target.id)
  }
}
