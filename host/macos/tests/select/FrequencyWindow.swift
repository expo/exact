extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    guard let window, !window.isVisible, let host = sessionView, host.bounds.width == 900
    else { fatalError("expected a 900 point settings window") }
    func control(_ name: String) -> SceneSelectView {
      guard let id = host.nodeByTestId(name), let view = host.views[id] as? SceneSelectView
      else { fatalError("missing pop-up \(name)") }
      return view
    }
    let field = host.views[host.nodeByTestId("editor")!] as! NSTextField
    let fixed = host.views[host.nodeByTestId("fixed")!] as! NSTextField
    let save = host.views[host.nodeByTestId("save")!] as! SceneControlView
    let status = control("status")
    let sound = host.views[host.nodeByTestId("sound")!] as! SceneSwitchView
    let repeatBox = host.views[host.nodeByTestId("repeat")!] as! SceneCheckboxView
    let boxed = host.views[host.nodeByTestId("boxed")!] as! SceneCheckboxView
    let tint = host.views[host.nodeByTestId("tint")!] as! SceneColorWellView
    tint.control.controlSize = .small
    tint.configure(host, tint.nodeId, host.snapshot!, false, "Tint", "tint")
    precondition(tint.control.controlSize == .small)
    precondition(window.makeFirstResponder(field))
    let editor = field.currentEditor() as! NSTextView
    editor.setMarkedText("かな", selectedRange: NSRange(1..<1), replacementRange: NSRange(0..<0))
    for size in [NSControl.ControlSize.mini, .small, .regular] {
      if size != .mini {
        // A user press commits composition first. Deliver just the state change.
        let snapshot = host.snapshot!
        let target = ExactSceneTarget(
          revision: snapshot.header.revision, node: save.nodeId,
          generation: snapshot.node(save.nodeId)!.generation)
        precondition(postAppPress(host.session!, target, snapshot))
        host.take()
      }
      window.layoutIfNeeded()
      for (view, native, other, fallback) in [
        (sound as MacFormView, NSSwitch() as NSControl, "mirror", NSControl.ControlSize.mini),
        (
          repeatBox, NSButton(checkboxWithTitle: "", target: nil, action: nil), "reminders",
          .regular
        ),
      ] {
        native.controlSize = size
        native.layoutSubtreeIfNeeded()
        func verify() {
          precondition(view.control.controlSize == size)
          precondition(view.frame.size == native.intrinsicContentSize)
          precondition(view.control.frame.size == native.intrinsicContentSize)
          precondition(view.control.integerValue == 1)
        }
        verify()
        let id = view.nodeId
        func reuse(_ next: UInt32) {
          view.resetForRecycle(newId: next)
          view.configure(host, next, host.snapshot!, false, "", nil)
          view.layoutSubtreeIfNeeded()
        }
        reuse(host.nodeByTestId(other)!)
        precondition(view.control.controlSize == fallback && view.control.integerValue == 0)
        reuse(id)
        verify()
      }
      precondition(boxed.bounds.size == NSSize(width: 32, height: 32))
      precondition(boxed.button.frame.size == repeatBox.button.frame.size)
      precondition(boxed.button.frame.midX == 16 && boxed.button.frame.midY == 16)
      precondition(boxed.button.controlSize == size && boxed.button.state == .on)
      let sample = NSTextField()
      let menu = NSPopUpButton()
      menu.addItem(withTitle: "Open")
      let reference = NSButton(title: "Save", target: nil, action: nil)
      let font = NSFont.systemFont(ofSize: NSFont.systemFontSize(for: size))
      for native in [sample, menu, reference] as [NSControl] {
        native.controlSize = size
        native.font = font
      }
      precondition(field.controlSize == size && status.popup.controlSize == size)
      precondition(field.font == font && status.popup.font == font)
      precondition(
        field.frame.height == sample.fittingSize.height && field.frame.width == 120,
        "field \(field.frame) vs \(sample.fittingSize)")
      precondition(
        status.frame.size == menu.fittingSize, "menu \(status.frame) vs \(menu.fittingSize)")
      precondition(
        save.frame.height == reference.fittingSize.height,
        "save \(save.frame) vs \(reference.fittingSize)")
      precondition(fixed.font?.pointSize == 18 && fixed.frame.height == 40)
      precondition(field.currentEditor() === editor && window.firstResponder === editor)
      precondition(editor.string == "かな" && editor.markedRange() == NSRange(0..<2))
      precondition(editor.selectedRange() == NSRange(1..<1))
    }
    editor.unmarkText()
    let grouped = control("grouped")
    let check = host.views[host.nodeByTestId("reminders")!] as! SceneCheckboxView
    let mirror = host.views[host.nodeByTestId("mirror")!] as! SceneSwitchView
    precondition(mirror.toggle.controlSize == .mini)
    precondition(check.button.accessibilityLabel() == "Reminders")
    precondition(grouped.popup.accessibilityLabel() == "Frequency")
    let label = check.superview as! MacControlLabel
    func click(_ label: MacControlLabel, _ x: CGFloat, down: Bool = true) {
      let point = NSPoint(x: x, y: label.bounds.midY)
      precondition(label.hitTest(label.convert(point, to: label.superview)) === label)
      func event(_ type: NSEvent.EventType) -> NSEvent {
        NSEvent.mouseEvent(
          with: type, location: label.convert(point, to: nil), modifierFlags: [],
          timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 1,
          clickCount: 1, pressure: 0)!
      }
      if down { label.mouseDown(with: event(.leftMouseDown)) }
      label.mouseUp(with: event(.leftMouseUp))
    }
    var failures: [String] = []
    if host.snapshot?.hiddenByAuthor(host.nodeByTestId("title")!) != true {
      failures.append("duplicate title")
    }
    click(label, 40, down: false)
    if mirror.toggle.state != .off { failures.append("release without press") }
    for id in ["day", "notes"] {
      let field = host.views[host.nodeByTestId(id)!]!
      let row = field.superview as! MacControlLabel
      _ = window.makeFirstResponder(nil)
      click(row, row.bounds.midX)
      let editor = (field as? SceneTextAreaScroll)?.textArea ?? field
      if window.firstResponder !== editor { failures.append(id) }
    }
    final class Presses: NSObject {
      var count = 0
      @objc func add() { count += 1 }
    }
    let presses = Presses()
    let time = host.views[host.nodeByTestId("time")!] as! MacTimePicker
    let timeLabel = time.superview as! MacControlLabel
    time.target = presses
    time.action = #selector(Presses.add)
    click(timeLabel, timeLabel.bounds.midX)
    if presses.count != 1 { failures.append("time") }
    let example = host.views[host.nodeByTestId("example")!] as! SceneTextAreaScroll
    let exampleLabel = example.superview as! MacControlLabel
    let previous = window.firstResponder
    click(exampleLabel, exampleLabel.bounds.midX)
    if window.firstResponder !== previous { failures.append("read-only placeholder") }
    let volume = host.views[host.nodeByTestId("volume")!] as! SceneRangeView
    let volumeLabel = volume.superview as! MacControlLabel
    click(volumeLabel, volumeLabel.bounds.midX)
    if window.firstResponder !== volume.slider { failures.append("slider") }
    if !failures.isEmpty {
      FileHandle.standardError.write(Data("Label failures \(failures)".utf8))
      exit(1)
    }
    for x in [40.0, label.bounds.midX] {
      click(label, x)
      precondition(mirror.toggle.state == (x == 40 ? .on : .off))
    }
    let center = NSPoint(x: check.bounds.midX, y: check.bounds.midY)
    precondition(label.hitTest(check.convert(center, to: label.superview)) === check.button)
    check.button.performClick(nil)
    precondition(mirror.toggle.state == .on)
    let plain = control("plain")
    let long = control("long")
    func fits(_ view: SceneSelectView) -> Bool {
      let popup = view.popup
      let title = popup.cell!.titleRect(forBounds: popup.bounds)
      return title.width >= popup.attributedTitle.size().width
    }
    for title in ["Daily", "Weekly", "Monthly"] {
      if title != "Daily" { precondition(grouped.selectValueFromScript(title)) }
      window.layoutIfNeeded()
      for view in [grouped, plain] {
        let popup = view.popup
        guard popup.title == title, popup.bounds.width >= popup.intrinsicContentSize.width,
          fits(view)
        else {
          let message = "\(title) needs \(popup.intrinsicContentSize) in \(popup.bounds)"
          FileHandle.standardError.write(Data(message.utf8))
          exit(1)
        }
      }
    }
    let pairs = ["largeFont", "besideLargeFont", "unmatched", "besideUnmatched"].map(control)
    let widths = pairs.map { $0.popup.bounds.width }
    guard widths == [97, 97, 97, 97],
      pairs.map(\.popup.title) == ["Monthly", "Monthly", "", "Monthly"], pairs.allSatisfy(fits)
    else {
      let message = "Expected whole titles in two 194-point rows, got widths \(widths)"
      FileHandle.standardError.write(Data(message.utf8))
      exit(1)
    }
    precondition(fits(long) && long.popup.bounds.width >= long.popup.intrinsicContentSize.width)
    let snapshot = host.snapshot!
    let root = host.nodeByTestId("root")!
    let target = ExactSceneTarget(
      revision: snapshot.header.revision, node: root, generation: snapshot.node(root)!.generation)
    precondition(postAppPress(host.session!, target, snapshot))
    host.take()
    window.layoutIfNeeded()
    let menu = NSPopUpButton()
    menu.addItem(withTitle: "Open")
    menu.controlSize = .mini
    menu.font = .systemFont(ofSize: 24)
    precondition(
      field.font?.pointSize == 24 && status.popup.font?.pointSize == 24
        && field.frame.height >= 24 && status.frame.width >= menu.fittingSize.width - 1
        && fixed.font?.pointSize == 18,
      "field \(field.frame), menu \(status.frame) expected \(menu.fittingSize)")
    window.setContentSize(NSSize(width: 320, height: host.bounds.height))
    window.layoutIfNeeded()
    let row = long.superview!.bounds
    precondition(row.width < long.popup.intrinsicContentSize.width)
    precondition(row.contains(long.frame) && !fits(long) && fits(grouped))
  }
}
