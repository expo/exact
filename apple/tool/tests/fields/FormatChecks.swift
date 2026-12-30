import Foundation

// Each host's `FormatProbe` presses the buttons and types in the editor.
extension FormatProbe {
  private func until(_ step: String, _ ready: () -> Bool) {
    let limit = Date().addingTimeInterval(8)
    repeat {
      if Date() > limit {
        return stop(step)
      }
      _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
    } while !ready()
  }

  /// Turns of the run loop in which a command that waits could run too early or once more.
  private func rest() {
    for _ in 0..<5 {
      _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
    }
  }

  private func check(_ passed: Bool, _ step: String) {
    if !passed { stop(step) }
  }

  private func stop(_ step: String) {
    fail("\(step): \(source.debugDescription) \(selection) \(text("edits")), log \(refusals)")
  }

  /// Why each `format` so far changed nothing, as `NSLog` wrote it.
  private var refusals: [String] {
    let start = "`format` with \"bold\" changes nothing. "
    let lines = (try? String(contentsOf: log, encoding: .utf8))?.split(separator: "\n") ?? []
    return lines.compactMap { line in
      line.range(of: start).map { String(line[$0.upperBound...]) }
    }
  }

  private var log: URL {
    FileManager.default.temporaryDirectory.appendingPathComponent(
      "formats-\(ProcessInfo.processInfo.processIdentifier).log")
  }

  /// The text without its marks, and the range between them.
  private func read(_ marked: String) -> (text: String, range: NSRange) {
    let parts = marked.components(separatedBy: "|").map { $0 as NSString }
    let length = parts.count == 3 ? parts[1].length : 0
    return (parts.map { $0 as String }.joined(), NSRange(location: parts[0].length, length: length))
  }

  private func open(_ button: String, _ index: Int = 0, source text: String) {
    press(button, index)
    until("\(button) \(index)") { self.text("body") == text && source == text }
  }

  func run() {
    // `NSLog` writes to the standard error, which a file takes for the time of the checks.
    let error = dup(2)
    let file = Darwin.open(log.path, O_WRONLY | O_CREAT | O_TRUNC | O_APPEND, 0o600)
    dup2(file, 2)
    close(file)
    formatAndRefuse()
    dup2(error, 2)
    close(error)
    try? FileManager.default.removeItem(at: log)
  }

  private func formatAndRefuse() {
    until("open") { isOpen }
    for index in 0..<3 {
      let before = read(text("before", index))
      let after = read(text("after", index))
      open("case", index, source: before.text)
      selection = before.range
      press("apply")
      until("case \(index)") { text("edits") == "[\(after.text)]" }
      check(source == after.text && selection == after.range && isEditing, "case \(index)")
      undo()
      until("undo \(index)") { text("edits") == "[\(after.text)][\(before.text)]" }
      check(source == before.text && selection == before.range, "undo \(index)")
    }

    open("compose", source: "a ")
    selection = NSRange(location: 2, length: 0)
    mark("木")
    until("the app hears the composition") { text("step") == "Step " }
    rest()
    check(source == "a 木" && isComposing, "the command ran in the composition")
    finish("木")
    until("both inputs after the composition") {
      text("edits").hasSuffix("[a 木][a 木****][a 木**~~~~**]")
    }
    rest()
    check(source == "a 木**~~~~**" && selection == NSRange(location: 7, length: 0), "once")

    leave()
    for button in ["missing", "other", "full"] { press(button) }
    let open = "No Markdown field with this id is open for editing."
    var said = [open, open, "It does not apply to this text or selection."]
    until("each refusal is in the log") { refusals == said }
    check(!isFocused("plain") && !isFocused("short"), "a refused command took the focus")

    area.isHidden = true
    press("apply")
    said.append("The field did not take the focus.")
    until("hidden editor") { refusals == said }
    area.isHidden = false
    for mode in ["inert", "readonly"] {
      press(mode)
      said.append(open)
      until(mode) { text("step") == "Step \(mode)" && refusals == said }
      check(!isEditing && source == "a 木**~~~~**", "edited while \(mode)")
    }

    self.open("hold", source: "a ")
    focus()
    selection = NSRange(location: 2, length: 0)
    mark("木")
    until("the command waits") { text("step") == "Step drop" }
    rest()
    check(refusals == said && isComposing, "a command that waits")
    mark("木木")
    said.append(open)
    until("the field went away") { refusals == said }
    rest()
    check(refusals == said, "the last command ran again")
  }
}
