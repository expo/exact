import UIKit

@MainActor func refreshListRotors(_ host: SessionView) {
  host.accessibilityCustomRotors = listRotors(host)
}

@MainActor private func listRotors(_ host: SessionView) -> [UIAccessibilityCustomRotor]? {
  guard let scene = host.snapshot else { return nil }
  var lists = Set<UInt32>()
  var rotors: [UIAccessibilityCustomRotor] = []
  let covered = coveredControllerRoots(host)
  for id in scene.order {
    let name = listRotorName(scene, id)
    guard !name.isEmpty, let list = UInt32(exactly: scene.parent(id)), !lists.contains(list),
      host.accessReachable(id, in: scene, covered: covered)
    else { continue }
    lists.insert(list)
    rotors.append(
      UIAccessibilityCustomRotor(name: name) { [weak host] predicate in
        guard let host, let current = host.snapshot else { return nil }
        let covered = coveredControllerRoots(host)
        let rows = current.children(list)
        let forward = predicate.searchDirection == .next
        // UIKit documents a nil current item for the first or last match.
        let item: UIAccessibilityCustomRotorItemResult? = predicate.currentItem
        let start = item?.targetElement
        var seeking = item == nil
        for offset in rows.indices {
          let row = rows[forward ? offset : rows.count - 1 - offset]
          guard host.accessReachable(row, in: current, covered: covered) else { continue }
          if seeking && listRotorName(current, row) != name { continue }
          let elements = host.accessibleTree(row).compactMap { $0 as? NSObject }
          if !seeking {
            seeking = elements.contains { $0 === start }
          } else if let element = elements.first(where: { $0.isAccessibilityElement }) {
            return UIAccessibilityCustomRotorItemResult(targetElement: element, targetRange: nil)
          }
        }
        return nil
      })
  }
  return rotors.isEmpty ? nil : rotors
}
