import UIKit

// A segmented control over radio buttons, its row and the touches beside it.

extension AccessibilityChecks {
  func checkRadioSize(_ host: SessionView, _ snapshot: Snapshot) {
    // Layout takes the height of each picker after it mounts. Wait for the last revision.
    if settledRevision != snapshot.header.revision {
      (settledRevision, settledPolls) = (snapshot.header.revision, 0)
    }
    settledPolls += 1
    guard settledPolls > 4 else { return poll() }
    func button(_ title: String) -> UIButton? {
      host.views.values.first { $0 is UIButton && $0.accessibilityLabel == title } as? UIButton
    }
    guard let write = button("Write"), let picker = hitControl(write) as? UISegmentedControl,
      picker.numberOfSegments == 3, picker.selectedSegmentIndex == (step == 2 ? 2 : 1),
      let resize = button("Resize")
    else {
      failures.append("unexpected picker or selection at step \(step)")
      return finish()
    }
    let row = write.convert(write.bounds, to: nil)
    if row.height != picker.bounds.height {
      failures.append("row \(row.height), picker \(picker.bounds.height) at step \(step)")
    }
    func checkEdges() {
      for y in [row.minY - 5, row.maxY + 5] {
        let hit = write.window?.hitTest(CGPoint(x: row.midX, y: y), with: nil)
        if enclosingControl(hit) !== write { failures.append("missed a touch beside the picker") }
      }
    }
    if picker.bounds.height < 34 {
      checkEdges()
      if step == 0 {
        host.refreshButtonAppearance()
        checkEdges()
      }
    }
    if step == 5 {
      if picker.bounds.height != picker.intrinsicContentSize.height {
        failures.append("largest text gave \(picker.bounds.height)")
      }
      records.append(["height": picker.bounds.height, "row": row.height])
      return finish()
    }
    guard let low = button("Ab cd"), let high = button("Ef gh"),
      let uneven = hitControl(low) as? UISegmentedControl, hitControl(high) === uneven,
      low.bounds.height == high.bounds.height, low.bounds.height > uneven.bounds.height
    else {
      failures.append("uneven minimum heights should keep the taller row")
      return finish()
    }
    guard let one = button("One"), let two = button("Two"),
      let group = UInt32(exactly: snapshot.parent(UInt32(one.tag)))
    else {
      failures.append("missing requirement on the Default group")
      return finish()
    }
    if step == 0 {
      // Reapply the same dirty group twice while its buttons cannot join.
      let pipe = Pipe()
      let saved = dup(STDERR_FILENO)
      precondition(saved >= 0 && dup2(pipe.fileHandleForWriting.fileDescriptor, STDERR_FILENO) >= 0)
      MainActor.assumeIsolated {
        for alpha: CGFloat in [0.5, 0.5, 1, 0.5, 1] {
          one.alpha = alpha
          applyRadioGroups(host, snapshot, false, [], [group])
        }
      }
      precondition(dup2(saved, STDERR_FILENO) >= 0)
      close(saved)
      pipe.fileHandleForWriting.closeFile()
      let log = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
      let warnings = log.split(separator: "\n").filter {
        $0.contains("Default requires segmented-control")
      }
      if warnings.count != 2 { failures.append("expected two distinct fallbacks, got \(log)") }
    }
    if (1...3).contains(step) {
      if hitControl(one) !== one || hitControl(two) !== two {
        failures.append("different bound sizes should split the picker")
      }
    } else if let defaults = hitControl(one) as? UISegmentedControl {
      if hitControl(two) !== defaults || defaults.numberOfSegments != 2 {
        failures.append("omitted and regular sizes should share a picker")
      }
    } else {
      failures.append("missing default picker")
    }
    guard let short = button("Short"), hitControl(short) === short,
      let mixed = UInt32(exactly: snapshot.parent(UInt32(short.tag))),
      snapshot.segmentFallback(mixed) == nil
    else {
      failures.append("mixed sizes need separate buttons")
      return finish()
    }
    guard let up = button("Up"), let clipped = hitControl(up) as? UISegmentedControl,
      let left = button("Left"), let compact = hitControl(left) as? UISegmentedControl
    else {
      failures.append("missing short or compact picker")
      return finish()
    }
    if clipped.bounds.height != 36 || clipped.frame.midY != up.frame.midY {
      failures.append("short picker \(clipped.frame), button \(up.frame)")
    }
    if compact.bounds.height != min(left.bounds.height, compact.intrinsicContentSize.height) {
      failures.append("compact picker \(compact.frame), button \(left.frame)")
    }
    guard let day = button("Day"), let tall = hitControl(day) as? UISegmentedControl,
      tall.bounds.height == 48, day.bounds.height >= 48
    else {
      failures.append("expected a 48-point picker for a size from state")
      return finish()
    }
    let regular = picker.intrinsicContentSize.height
    if let first = records.first?["identities"] as? UISegmentedControl, first !== picker {
      failures.append("replaced the picker")
    }
    records.append([
      "height": picker.bounds.height, "row": write.bounds.height, "identities": picker,
    ])
    guard picker.bounds.height == ((1...3).contains(step) ? 48 : regular),
      picker.frame.midY == write.frame.midY, picker.bounds.height <= write.bounds.height
    else {
      failures.append(
        "wrong picker geometry at step \(step): \(picker.frame), button \(write.frame)")
      return finish()
    }
    waitingFor = snapshot.header.revision
    step += 1
    if step == 5 {
      guard #available(iOS 17, *), let window = host.window else {
        failures.append("the largest text size needs iOS 17")
        return finish()
      }
      window.traitOverrides.preferredContentSizeCategory = .accessibilityExtraExtraExtraLarge
    } else if step == 2 || step == 3 {
      picker.selectedSegmentIndex = step == 2 ? 2 : 1
      picker.sendActions(for: .valueChanged)
    } else {
      resize.sendActions(for: .touchUpInside)
    }
    poll()
  }
}
