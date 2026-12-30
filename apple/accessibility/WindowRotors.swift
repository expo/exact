import UIKit

private struct RotorWindow {
  struct Match {
    let position: Int
    let top: Double?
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
      guard parts.count == 3, let position = Int(parts[0]) else { return nil }
      let top = Double(parts[1])
      guard parts[1] == "-" || top?.isFinite == true else { return nil }
      return Match(position: position, top: top, key: parts[2])
    }
  }

  func sameOrder(as prior: RotorWindow) -> Bool {
    name == prior.name
      && matches.elementsEqual(prior.matches) {
        $0.position == $1.position && $0.key == $1.key
      }
  }
}

private var searchKey: UnsafeRawPointer {
  unsafeBitCast(RotorWindow.Match.self, to: UnsafeRawPointer.self)
}

@MainActor func supportsWindowRotors(_: SessionView) -> Bool { true }

@MainActor func cancelWindowRotor(_ host: SessionView) {
  objc_setAssociatedObject(host, searchKey, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}

@MainActor func settlingRotor(_ host: SessionView) -> Bool {
  objc_getAssociatedObject(host, searchKey) != nil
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
    objc_setAssociatedObject(host, searchKey, token, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    func active() -> Bool { objc_getAssociatedObject(host, searchKey) as? NSObject === token }
    defer {
      if active() { cancelWindowRotor(host) }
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
    let origin = scroll.contentOffset
    @MainActor func move(_ change: () -> Void) {
      // Report the exact landing even at a clamped edge. A delegate report
      // during the write may otherwise prefetch past it or stay quiet.
      let applying = host.reports.applying
      host.reports.applying = true
      let before = scroll.contentOffset
      change()
      host.reports.applying = applying
      guard active() else { return }
      host.enqueueScroll(
        scroll, allowQuiet: false, interactive: false, written: before != scroll.contentOffset)
      host.flushReports(finishedOnly: true)
    }
    for i in shown.matches.indices {
      let index = next ? i : shown.matches.count - 1 - i
      let position = shown.matches[index].position
      guard next ? position > from : position < from else { continue }
      // Measuring the new window can move the row beyond the estimated landing.
      var seeks = 0
      while active(), let applied = host.snapshot {
        guard let top = shown.matches[index].top else { break }
        if let offset = shown.positions.firstIndex(of: position) {
          let row = applied.children(list)[offset]
          guard
            host.accessReachable(
              row, in: applied, covered: coveredControllerRoots(host), within: root),
            let first = rotorStops(host.accessibleTree(row, inside: true)).first
          else { break }
          let port = scroll.bounds.inset(by: scroll.adjustedContentInset)
          if let (parent, box) = host.placement(row),
            port.intersects(parent.convert(box, to: scroll))
          {
            return UIAccessibilityCustomRotorItemResult(targetElement: first, targetRange: nil)
          }
        }
        guard seeks < 4, host.acknowledgement == nil, !host.applyingRevision else { return nil }
        seeks += 1
        move { host.seekRow(scroll, at: top) }
        guard active(), let updated = current(), updated.sameOrder(as: shown) else { return nil }
        shown = updated
      }
    }
    // A hidden match can only be identified after mounting it.
    if active(), scroll.contentOffset != origin {
      move { scroll.setContentOffset(origin, animated: false) }
    }
    return nil
  }
}
