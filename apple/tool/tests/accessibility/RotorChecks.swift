import UIKit

// VoiceOver rotors over mounted rows, pages and the rows of a virtualized list.

extension AccessibilityChecks {
  func search(
    _ rotor: UIAccessibilityCustomRotor?, from start: NSObject? = nil, backwards: Bool = false
  ) -> NSObject? {
    let query = UIAccessibilityCustomRotorSearchPredicate()
    if let start {
      query.currentItem = UIAccessibilityCustomRotorItemResult(
        targetElement: start, targetRange: nil)
    }
    query.searchDirection = backwards ? .previous : .next
    return rotor?.itemSearchBlock(query)?.targetElement as? NSObject
  }

  func checkQuietRotor(_ host: SessionView) {
    func view(_ id: String) -> UIView? {
      host.views.values.first { $0.accessibilityIdentifier == id }
    }
    guard let scroll = view("answers") as? UIScrollView,
      let rotor = host.accessibilityCustomRotors?.first, rotor.name == "Missed %"
    else {
      failures.append("Missing quiet list or rotor")
      return finish()
    }
    func seek(_ id: String, from: String? = nil, backwards: Bool = false) -> Bool {
      let start = from.flatMap(view)
      guard from == nil || start != nil,
        let hit = search(rotor, from: start, backwards: backwards) as? UIView,
        hit === view(id)
      else { return false }
      return scroll.bounds.contains(hit.convert(hit.bounds, to: scroll))
    }
    let overscan = view("Row 6") != nil && seek("Row 6", from: "Row 0")
    let distant = seek("Row 1500", from: "Row 6")
    let tail = seek("Row 1999", from: "Row 1500")
    let previous = seek("Row 1500", from: "Row 1999", backwards: true)
    // Simulate a clamped offset before the delegate has reported the tail.
    let delegate = scroll.delegate
    scroll.delegate = nil
    scroll.contentOffset.y = scroll.contentSize.height - scroll.bounds.height
    scroll.delegate = delegate
    let clamped = view("Row 1999") == nil && seek("Row 1999", backwards: true)
    let prior = scroll.contentOffset
    if search(rotor, from: view("Row 1999")) != nil || scroll.contentOffset != prior
      || view("Row 1999") == nil
    {
      failures.append(
        "An inaccessible last match moved the list from \(prior) to \(scroll.contentOffset)")
    }
    records.append([
      "overscan": overscan, "distant": distant, "tail": tail, "previous": previous,
      "clamped": clamped,
    ])
    finish()
  }

  func checkRotorWindow(_ host: SessionView) {
    func view(_ id: String) -> UIView? {
      host.views.values.first { $0.accessibilityIdentifier == id }
    }
    func state() -> String {
      guard let scene = host.snapshot else { return "" }
      return scene.order.lazy.map { scene.text($0) }.first { $0.hasPrefix("Presses ") } ?? ""
    }
    guard let scroll = view("answers") as? UIScrollView,
      let rotor = host.accessibilityCustomRotors?.first, rotor.name == "Missed answers"
    else {
      failures.append("Missing list or rotor at step \(step)")
      return finish()
    }
    switch step {
    case 1, 5:
      guard let c = view("C"), scroll.contentOffset.y > 1000, view("A") == nil,
        c.accessibilityTraits.contains(.button),
        scroll.bounds.contains(c.convert(c.bounds, to: scroll))
      else {
        failures.append("C was not visible in a distant window at step \(step)")
        return finish()
      }
      let target = c.accessibilityIdentifier
      let prior = search(retainedRotor, from: c, backwards: true) as? UIView
      if prior == nil || prior !== view("B") {
        failures.append("Previous missed B at step \(step)")
      }
      if step == 1 {
        records.append([
          "next": target ?? "", "previous": prior?.accessibilityIdentifier ?? "", "state": state(),
        ])
      }
    case 3, 6:
      (view(step == 3 ? "move" : "remove") as? UIControl)?.sendActions(for: .touchUpInside)
    default:
      guard let a = view("A"), let b = view("B"), view("C") == nil else {
        failures.append("Expected A and B and no C at step \(step)")
        return finish()
      }
      switch step {
      case 0:
        retainedRotor = rotor
        if search(rotor, from: a) !== b { failures.append("Skipped B") }
        let next = search(rotor, from: b)
        if next == nil || next !== view("C") { failures.append("Next missed C") }
      case 2:
        var overtaken = false
        let watch = scroll.observe(\.contentOffset) { _, _ in
          if !overtaken {
            overtaken = true
            overtaken =
              self.search(host.accessibilityCustomRotors?.first, from: b, backwards: true) === a
          }
        }
        let stale = search(retainedRotor, from: b)
        watch.invalidate()
        records.append(["previousWon": overtaken, "superseded": stale == nil])
      case 4:
        let stale = search(rotor, from: b)
        let moved = host.snapshot?.order.contains(where: { host.snapshot?.text($0) == "moved" })
        records.append(["moved": moved == true, "cancelled": stale == nil])
      default:
        let removed = search(retainedRotor, from: b) == nil
        records.append(["removed": removed, "state": state()])
        let last = search(rotor, backwards: true)
        if last == nil || last !== view("Answer 1999") || !state().hasSuffix("count 2000") {
          failures.append("Lost the last match while loading another page at \(state())")
        }
        var mountedWon = false
        let watch = scroll.observe(\.contentOffset) { _, _ in
          guard let x = view("X") else { return }
          let other = host.accessibilityCustomRotors?.first { $0.name == "Other" }
          mountedWon = self.search(other) === x
        }
        let stale = search(rotor)
        watch.invalidate()
        if !mountedWon || stale != nil {
          failures.append("Mounted search won \(mountedWon), stale answer \(stale != nil)")
        }
        return finish()
      }
    }
    step += 1
    poll()
  }

  func checkRotor(_ host: SessionView, _ snapshot: Snapshot) {
    func button(_ id: String) -> UIControl? {
      host.views.values.first { $0.accessibilityIdentifier == id } as? UIControl
    }
    let offered = host.accessibilityCustomRotors?.first
    let actions = ["mark", "update", "hold", "hold", "toggle", "toggle"]
    switch step {
    case 0, 3, 5:
      if offered != nil || search(retainedRotor) != nil {
        failures.append("Rotor on an empty, inert or missing list at step \(step)")
      }
    default:
      guard let a = button("A"), let update = button("update"),
        let rotor = offered, rotor.name == "Missed answers",
        let list = UInt32(exactly: snapshot.parent(a.tag)), let node = snapshot.node(list),
        let presses = snapshot.order.first(where: { snapshot.text($0).hasPrefix("Presses ") })
      else {
        failures.append("Missing rotor or controls at step \(step)")
        return finish()
      }
      if step == 1 {
        retainedRotor = rotor
        let stale = MainActor.assumeIsolated {
          listRotor(host, host, list, node.generation &+ 1, "Missed answers")
        }
        if search(stale) != nil { failures.append("Wrong list generation answered") }
      }
      if step == 6 {
        if search(retainedRotor) != nil { failures.append("Retired rotor reached the new list") }
        host.dispose()
        if host.accessibilityCustomRotors != nil || search(rotor) != nil {
          failures.append("Rotor survived disposal")
        }
        return finish()
      }
      let expected = step == 1 ? ["A", "B", "C", "D"] : ["A", "C", "B", "D"]
      let rows = snapshot.order.compactMap { id -> String? in
        guard let view = host.views[id], let key = view.accessibilityIdentifier,
          expected.contains(key), view.isAccessibilityElement,
          view.accessibilityTraits.contains(.button)
        else { return nil }
        return key
      }
      if rows != expected {
        failures.append("Expected accessible buttons \(expected), got \(rows)")
      }
      for start in [nil, update] {
        if search(rotor, from: start) !== a
          || search(rotor, from: start, backwards: true) !== button("C")
        {
          failures.append(
            "Wrong endpoints from \(start == nil ? "no item" : "outside") at step \(step)")
        }
      }
      let next = search(retainedRotor, from: a)
      if step != 1 && search(rotor, from: next) != nil {
        failures.append("A corrected answer stayed in the rotor")
      }
      let prior = search(retainedRotor, from: next, backwards: true)
      records.append([
        "next": (next as? UIControl)?.accessibilityIdentifier ?? "",
        "previous": prior === a ? "A" : "",
        "presses": snapshot.text(presses),
      ])
    }
    waitingFor = snapshot.header.revision
    button(actions[step])?.sendActions(for: .touchUpInside)
    step += 1
    poll()
  }

  func checkRotorPages(_ host: SessionView) {
    func button(_ id: String) -> UIControl? {
      host.views.values.first { $0.accessibilityIdentifier == id } as? UIControl
    }
    guard let window = host.window, let root = window.rootViewController,
      let control = button(["open", "show", "done", "leave", "open"][step]),
      control.window === window,
      let page = sequence(first: control as UIResponder, next: \.next)
        .compactMap({ $0 as? UIViewController }).first,
      page.transitionCoordinator == nil, !page.isBeingPresented
    else { return poll() }
    if step == 1 || step == 2 {
      let sheet = step == 2
      let prefix = sheet ? "sheet" : ""
      guard let a = button(prefix + "A"), let b = button(prefix + "B"),
        a.isDescendant(of: page.view), b.isDescendant(of: page.view)
      else { return poll() }
      guard let rotors = page.view.accessibilityCustomRotors, rotors.count == 1,
        let rotor = rotors.first, let start = sheet ? a : button("moreA")
      else {
        failures.append("Missing or duplicate rotor at step \(step)")
        return finish()
      }
      let next = search(rotor, from: start)
      let prior = search(rotor, from: b, backwards: true)
      records.append(["name": rotor.name, "next": next === b, "previous": prior === a])
      if sheet {
        rotorSheet = page.view
        if rotorPage?.accessibilityCustomRotors != nil || search(retainedRotor) != nil {
          failures.append("Covered page answered")
        }
      } else {
        rotorPage = page.view
        retainedRotor = rotor
      }
    } else if step == 3 {
      guard root.presentedViewController == nil else { return poll() }
      if rotorSheet?.accessibilityCustomRotors != nil || search(retainedRotor) !== button("A") {
        failures.append("Dismissal did not restore the page rotor")
      }
    } else if step == 4 {
      if rotorPage?.accessibilityCustomRotors != nil || search(retainedRotor) != nil {
        failures.append("Popped page answered")
      }
      return finish()
    }
    step += 1
    control.sendActions(for: .touchUpInside)
    poll()
  }
}

private func listRotor(_: some UIView, _: UIView, _: UInt32, _: UInt32, _: String)
  -> UIAccessibilityCustomRotor
{
  preconditionFailure("The rotor fixture must link the list reader")
}
