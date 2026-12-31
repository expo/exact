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

@inline(__always) private func windowRotorName<T>(_: T) -> String? { nil }
@inline(__always) private func cancelRotor<T>(_: T) {}
@inline(__always) private func searchWindowRotor<T>(
  _: T, _: ListRotor, _: NSAccessibilityCustomRotor.SearchParameters
) -> NSAccessibilityCustomRotor.ItemResult? { nil }

extension SceneScrollView: NSAccessibilityCustomRotorItemSearchDelegate {
  fileprivate var rotorScene: Snapshot? {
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
    let value = listRotorName(scene, nodeId)
    if value.hasPrefix("\n") {
      guard let name = windowRotorName(value) else { return [] }
      return [ListRotor(self, generation, name)]
    }
    for row in scene.children(nodeId) {
      let name = listRotorName(scene, row)
      if !name.isEmpty { return [ListRotor(self, generation, name)] }
    }
    return []
  }

  fileprivate func rotorElements(_ row: UInt32, _ scene: Snapshot, _ host: SessionView) -> [Any] {
    func elements(_ id: UInt32) -> [Any] {
      guard !scene.isAccessibilityHidden(id), !scene.displayNone(id) else { return [] }
      guard let view = host.views[id] else { return scene.children(id).flatMap(elements) }
      guard view.isDescendant(of: self), !view.isHiddenOrHasHiddenAncestor else { return [] }
      if let box = view as? SceneBoxView, box.axRole == .group, !box.isPressable {
        return scene.children(id).flatMap(elements)
      }
      return NSAccessibility.unignoredChildren(from: [view])
    }
    return elements(row)
  }

  fileprivate func rotorResult(_ stops: [Any], _ filter: String) -> NSAccessibilityCustomRotor
    .ItemResult?
  {
    guard let first = stops.first as? NSAccessibilityElementProtocol
    else { return nil }
    if !filter.isEmpty {
      guard let item = first as? NSAccessibilityProtocol else { return nil }
      let name = [
        item.accessibilityLabel(), item.accessibilityTitle(),
        item.accessibilityValue() as? String,
      ].compactMap { $0 }.first { !$0.isEmpty }
      guard name?.localizedCaseInsensitiveContains(filter) == true else { return nil }
    }
    return .init(targetElement: first)
  }

  func rotor(
    _ rotor: NSAccessibilityCustomRotor,
    resultFor query: NSAccessibilityCustomRotor.SearchParameters
  ) -> NSAccessibilityCustomRotor.ItemResult? {
    guard let rotor = rotor as? ListRotor, rotor.list == nodeId, rotor.generation == nodeGeneration,
      let scene = rotorScene, let host
    else { return nil }
    cancelRotor(host)
    if listRotorName(scene, nodeId).hasPrefix("\n") {
      return searchWindowRotor(self, rotor, query)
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
      let stops = rotorElements(row, scene, host)
      if stops.contains(where: { $0 as AnyObject === start }) { break }
      if name == rotor.label, let match = rotorResult(stops, query.filterString) {
        result = match
      }
    }
    return result
  }
}
