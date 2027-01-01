import ObjectiveC
import UIKit

@MainActor private func presentedRouteView(_: some UIView) -> UIView? { nil }

/// Offers the presses of other buttons as actions on the element that names them (LLP 1114.008).
@MainActor private final class AccessActions {
  static let key = unsafeBitCast(AccessActions.self, to: UnsafeRawPointer.self)

  private var owners = Set<UInt32>()
  private var elements: [UInt32: NSObject] = [:]

  static func held(by host: SessionView) -> AccessActions? {
    objc_getAssociatedObject(host, key) as? AccessActions
  }

  func bind(_ host: SessionView, adding rows: [UInt32] = []) {
    owners.formUnion(rows)
    guard !owners.isEmpty, let scene = host.snapshot else { return }
    let scope = Scope(host, scene)
    var next: [UInt32: (element: NSObject, actions: [ElementAction])] = [:]
    for id in owners {
      let buttons = Self.buttons(id, in: scene)
      guard !buttons.isEmpty else {
        owners.remove(id)
        continue
      }
      guard
        let element: NSObject = Self.barButton(host, id) ?? host.views[id]
          ?? host.accessObjects[id]?.1
      else { continue }
      let actions = buttons.compactMap { button -> ElementAction? in
        guard let node = scene.node(button),
          Self.target(host, button, node.generation, in: scene, scope: scope) != nil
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

  private static func buttons(_ id: UInt32, in scene: Snapshot) -> [UInt32] {
    let targets = stringBytes {
      exact_snapshot_side_text(scene.raw, SceneTable.accessactions.rawValue, UInt64(id), $0)
    }
    return targets.split(separator: " ").compactMap { UInt32($0) }
  }

  private static func barButton(_ host: SessionView, _ id: UInt32) -> UIBarButtonItem? {
    #if NAV_CHROME
      guard let window = host.window ?? presentedRouteView(host)?.window,
        let (_, item) = host.sharingBarItem(id, in: window),
        item.primaryAction != nil
      else { return nil }
      return item
    #else
      return nil
    #endif
  }

  private struct Scope {
    let covered: Set<UInt32>?
    let modal: UInt32?

    @MainActor init(_ host: SessionView, _ scene: Snapshot) {
      covered = coveredControllerRoots(host)
      // UIKit can change pane coverage between scene revisions. The last
      // announced modal may no longer be the one VoiceOver can reach.
      #if ALERTS
        let sheet = scene.hasModal ? host.dialogues.frontDialog : nil
      #else
        let sheet: UInt32? = nil
      #endif
      modal = host.inlineModal(in: scene, covered: covered, within: sheet)
    }
  }

  private static func target(
    _ host: SessionView, _ id: UInt32, _ generation: UInt32, in scene: Snapshot,
    scope: Scope
  ) -> NSObject? {
    guard scene.acceptsTarget(id, generation: generation),
      let node = scene.node(id), node.flags & SceneFlag.disabled == 0
    else { return nil }
    let path = sequence(first: id) { UInt32(exactly: scene.parent($0)) }
    #if ALERTS
      let dialog = path.first { host.dialogues.row($0) != nil }
      guard host.dialogues.hearsShortcuts(dialog) else { return nil }
    #else
      let dialog: UInt32? = nil
    #endif
    if let modal = scope.modal, !path.contains(modal) { return nil }
    // The scene admits a native bar button across the header it replaces.
    if let item = barButton(host, id) {
      return item.isEnabled && !host.accessPathHidden(id, in: scene, covered: scope.covered)
        ? item : nil
    }
    guard host.accessReachable(id, in: scene, covered: scope.covered, within: dialog) else {
      return nil
    }
    return host.views[id] as? UIControl
  }

  private static func action(
    _ host: SessionView, _ id: UInt32, _ generation: UInt32, named name: String
  ) -> ElementAction {
    let action = ElementAction(name: name) { [weak host] _ in
      guard let host, let scene = host.snapshot,
        let button = target(
          host, id, generation, in: scene, scope: Scope(host, scene))
      else { return false }
      if let control = button as? UIControl {
        host.press(control)
      } else {
        host.dispatchPress(id, generation: generation, snapshot: scene)
      }
      return true
    }
    action.button = id
    action.generation = generation
    return action
  }

  /// VoiceOver holds the actions it is reading out, so equal ones stay in place.
  private static func replace(_ actions: [ElementAction], on element: NSObject) {
    let same = elementActions(.named, on: element).elementsEqual(actions) {
      $0.button == $1.button && $0.generation == $1.generation && $0.name == $1.name
    }
    if !same { setElementActions(.named, actions, on: element) }
  }
}

/// Runs after each scene that UIKit shows.
@MainActor func refreshAccessActions(_ host: SessionView, _ revision: Revision) {
  let rows = revision.access_actions.map(\.node)
  if let held = AccessActions.held(by: host) { return held.bind(host, adding: rows) }
  guard !rows.isEmpty else { return }
  let actions = AccessActions()
  objc_setAssociatedObject(host, AccessActions.key, actions, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  actions.bind(host, adding: rows)
}

/// Runs when VoiceOver has asked for the tree, which makes the elements of text that has no view.
@MainActor func refreshAccessActions(_ host: SessionView) {
  AccessActions.held(by: host)?.bind(host)
}
