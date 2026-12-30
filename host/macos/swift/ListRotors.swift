import AppKit

private final class ListRotor: NSAccessibilityCustomRotor {
  let list: UInt32
  let generation: UInt32

  init(_ scroll: SceneScrollView, _ generation: UInt32, _ name: String) {
    list = scroll.nodeId
    self.generation = generation
    super.init(rotorType: .custom, itemSearchDelegate: scroll)
    label = name
  }
}

extension SceneScrollView: NSAccessibilityCustomRotorItemSearchDelegate {
  private var rotorScene: Snapshot? {
    guard let host, !host.retired, host.session != nil, !host.routeSheets.transitioning,
      let window, window === macInputWindow(host), !axHidden, !isHiddenOrHasHiddenAncestor,
      let scene = host.snapshot
    else { return nil }
    let path = scene.path(nodeId)
    guard scene.isShown(path, in: host), macModalDialog(host).map(path.contains) != false,
      !path.contains(where: host.routeRoots.hides)
    else { return nil }
    hearMacReader(host)
    guard host.views[nodeId] === self else { return nil }
    return scene
  }

  override func accessibilityCustomRotors() -> [NSAccessibilityCustomRotor] {
    guard let scene = rotorScene, let generation = nodeGeneration else { return [] }
    for row in scene.children(nodeId) {
      let name = listRotorName(scene, row)
      if !name.isEmpty { return [ListRotor(self, generation, name)] }
    }
    return []
  }

  func rotor(
    _ rotor: NSAccessibilityCustomRotor,
    resultFor query: NSAccessibilityCustomRotor.SearchParameters
  ) -> NSAccessibilityCustomRotor.ItemResult? {
    guard let rotor = rotor as? ListRotor, rotor.list == nodeId, rotor.generation == nodeGeneration,
      let scene = rotorScene, let host
    else { return nil }
    func elements(_ id: UInt32) -> [Any] {
      guard !scene.isAccessibilityHidden(id), !scene.displayNone(id) else { return [] }
      guard let view = host.views[id] else { return scene.children(id).flatMap(elements) }
      guard view.isDescendant(of: self), !view.isHiddenOrHasHiddenAncestor else { return [] }
      if let box = view as? SceneBoxView, box.axRole == .group, !box.isPressable {
        return scene.children(id).flatMap(elements)
      }
      return NSAccessibility.unignoredChildren(from: [view])
    }
    let start = query.currentItem?.targetElement
    let control = start as? NSView ?? (start as? NSCell)?.controlView
    let rows = scene.children(nodeId)
    var result: NSAccessibilityCustomRotor.ItemResult?
    // Search back toward the current row so an outside start enters at the nearest end.
    for offset in rows.indices {
      let row = rows[query.searchDirection == .next ? rows.count - 1 - offset : offset]
      let name = listRotorName(scene, row)
      // A cell belongs to its control. Skip accessibility traversal of unrelated rows.
      if let control, let view = host.views[row] {
        if control.isDescendant(of: view) { break }
        if name != rotor.label { continue }
      } else if start == nil && name != rotor.label {
        continue
      }
      let stops = elements(row)
      if stops.contains(where: { $0 as AnyObject === start }) { break }
      guard name == rotor.label, let first = stops.first as? NSAccessibilityElementProtocol
      else { continue }
      if !query.filterString.isEmpty {
        guard let item = first as? NSAccessibilityProtocol else { continue }
        let name = [
          item.accessibilityLabel(), item.accessibilityTitle(),
          item.accessibilityValue() as? String,
        ].compactMap { $0 }.first { !$0.isEmpty }
        guard name?.localizedCaseInsensitiveContains(query.filterString) == true else { continue }
      }
      result = .init(targetElement: first)
    }
    return result
  }
}
