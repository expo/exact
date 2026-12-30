import UIKit

private struct RotorWindow {
  struct Match {
    let position: Int
    let top: Double
    let key: Substring
  }

  let name: String
  let count: Int
  let positions: [Int]
  let matches: [Match]

  init?(_ value: String) {
    var lines = value.split(separator: "\n").makeIterator()
    guard let name = lines.next()?.removingPercentEncoding, let rows = lines.next() else {
      return nil
    }
    let numbers = rows.split(separator: " ").compactMap { Int($0) }
    guard let count = numbers.first else { return nil }
    self.name = name
    self.count = count
    positions = numbers.dropFirst().map { $0 - 1 }
    matches = lines.compactMap { line in
      let parts = line.split(separator: " ", omittingEmptySubsequences: false)
      guard parts.count == 3, let position = Int(parts[0]), let top = Double(parts[1]),
        top.isFinite
      else { return nil }
      return Match(position: position, top: top, key: parts[2])
    }
  }

  func sameOrder(as prior: RotorWindow) -> Bool {
    name == prior.name && count == prior.count
      && matches.elementsEqual(prior.matches) {
        $0.position == $1.position && $0.key == $1.key
      }
  }
}

@MainActor func windowRotor(
  _ host: SessionView, _ scope: UIView, _ list: UInt32, _ value: String
) -> UIAccessibilityCustomRotor? {
  guard let window = RotorWindow(value), !window.matches.isEmpty,
    let generation = host.snapshot?.node(list)?.generation,
    let scroll = host.views[list] as? UIScrollView
  else { return nil }
  let name = window.name
  let root = scope === host ? nil : UInt32(exactly: scope.tag)
  return UIAccessibilityCustomRotor(name: name) { [weak host, weak scope, weak scroll] predicate in
    guard let host, let scope, let scroll, let session = host.session else { return nil }
    @MainActor func current() -> RotorWindow? {
      guard host.session == session, host.failure == nil, let scene = host.snapshot,
        scene.node(list)?.generation == generation, host.views[list] === scroll,
        host.showsList(list, in: scope),
        host.accessReachable(list, in: scene, covered: coveredControllerRoots(host), within: root),
        let window = RotorWindow(listRotorName(scene, list)), window.name == name,
        window.positions.count == scene.childCount(list)
      else { return nil }
      return window
    }
    guard var shown = current(), let scene = host.snapshot else { return nil }
    // A new query can come from a fresh rotor while UIKit reports the scroll.
    let token = NSObject()
    let key = unsafeBitCast(RotorWindow.Match.self, to: UnsafeRawPointer.self)
    objc_setAssociatedObject(scroll, key, token, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    defer {
      if objc_getAssociatedObject(scroll, key) as? NSObject === token {
        objc_setAssociatedObject(scroll, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      }
    }
    let item: UIAccessibilityCustomRotorItemResult? = predicate.currentItem
    let next = predicate.searchDirection == .next
    var from = next ? -1 : shown.count
    if let start = item?.targetElement {
      for (row, position) in zip(scene.children(list), shown.positions) where position >= 0 {
        if rotorStops(host.accessibleTree(row, inside: true)).contains(where: { $0 === start }) {
          from = position
          break
        }
      }
    }
    for i in shown.matches.indices {
      let match = shown.matches[next ? i : shown.matches.count - 1 - i]
      guard next ? match.position > from : match.position < from else { continue }
      guard objc_getAssociatedObject(scroll, key) as? NSObject === token else { return nil }
      if !shown.positions.contains(match.position) {
        guard host.acknowledgement == nil, !host.applyingRevision else { return nil }
        host.seekRow(scroll, at: match.top)
        // UIKit needs its answer before the search block returns. Apply the
        // list's scroll report now, then resolve the key in that revision.
        host.flushReports(finishedOnly: true)
        guard let updated = current(), updated.sameOrder(as: shown) else { return nil }
        shown = updated
      }
      guard objc_getAssociatedObject(scroll, key) as? NSObject === token,
        let offset = shown.positions.firstIndex(of: match.position),
        let applied = host.snapshot
      else { return nil }
      let row = applied.children(list)[offset]
      if let first = rotorStops(host.accessibleTree(row, inside: true)).first {
        return UIAccessibilityCustomRotorItemResult(targetElement: first, targetRange: nil)
      }
    }
    return nil
  }
}
