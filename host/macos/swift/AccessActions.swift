import AppKit

/// Offers the presses of other buttons as actions on the element that names them (LLP 1114.008).
@MainActor struct MacAccessActions {
  /// A type of its own, because a swipe row and a reorder handle put actions on elements too.
  final class Action: NSAccessibilityCustomAction {
    var button: UInt32 = 0
    var generation: UInt32 = 0
  }

  private var owners = Set<UInt32>()
  private var elements: [UInt32: NSAccessibilityProtocol] = [:]

  mutating func applied(_ host: SessionView, _ revision: Revision) {
    owners.formUnion(revision.access_actions.map(\.node))
    guard !owners.isEmpty, let scene = host.snapshot else { return }
    var next: [UInt32: (element: NSAccessibilityProtocol, actions: [Action])] = [:]
    for id in owners {
      let buttons = scene.sideText(id, .accessactions).split(separator: " ")
        .compactMap { UInt32($0) }
      guard !buttons.isEmpty else {
        owners.remove(id)
        continue
      }
      // The cell of a text field speaks for the field.
      guard let view = host.views[id],
        let element = NSAccessibility.unignoredDescendant(of: view) as? NSAccessibilityProtocol
      else { continue }
      let actions = buttons.compactMap { button -> Action? in
        guard let node = scene.node(button), Self.offers(button, node.generation, in: scene)
        else { return nil }
        return Self.action(host, button, node.generation, named: scene.name(button))
      }
      next[id] = (element, actions)
    }
    // A recycled view can already belong to another owner, so clear before setting.
    for (id, element) in elements where next[id]?.element !== element {
      Self.replace([], on: element)
    }
    for (element, actions) in next.values { Self.replace(actions, on: element) }
    elements = next.mapValues(\.element)
  }

  private static func offers(_ id: UInt32, _ generation: UInt32, in scene: Snapshot) -> Bool {
    guard scene.acceptsTarget(id, generation: generation), let node = scene.node(id) else {
      return false
    }
    return node.flags & SceneFlag.disabled == 0 && !scene.isAccessibilityHidden(id)
  }

  private static func action(
    _ host: SessionView, _ id: UInt32, _ generation: UInt32, named name: String
  ) -> Action {
    let action = Action(name: name) { [weak host] in
      guard let host, let scene = host.snapshot, offers(id, generation, in: scene) else {
        return false
      }
      return host.performAccessiblePress(id)
    }
    action.button = id
    action.generation = generation
    return action
  }

  /// VoiceOver holds the actions it is reading out, so equal ones stay in place.
  private static func replace(_ actions: [Action], on element: NSAccessibilityProtocol) {
    let present = element.accessibilityCustomActions() ?? []
    let held = present.compactMap { $0 as? Action }
    let same = held.elementsEqual(actions) {
      $0.button == $1.button && $0.generation == $1.generation && $0.name == $1.name
    }
    guard !same else { return }
    element.setAccessibilityCustomActions(present.filter { !($0 is Action) } + actions)
  }
}
