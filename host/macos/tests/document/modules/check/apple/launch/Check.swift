import AppKit

/// Edits, saves and closes the window as a person would. `LESSON_CHECK` names the steps.
enum CheckLaunch: ExactLaunchPart {
  static func launch() throws -> () -> Void {
    Task { @MainActor in
      let mode = ProcessInfo.processInfo.environment["LESSON_CHECK"] ?? ""
      await Check().run(mode)
    }
    return {}
  }
}

private func require(_ holds: Bool, _ what: String = "", line: Int = #line) {
  if holds { return }
  fputs("line \(line): \(what)\n", stderr)
  exit(1)
}

@MainActor private struct Check {
  private let files = FileManager.default
  private let home = FileManager.default.homeDirectoryForCurrentUser
  private var hold: URL { home.appendingPathComponent("hold") }

  private func until(_ what: String, _ ready: () -> Bool) async {
    let deadline = Date(timeIntervalSinceNow: 20)
    while !ready() {
      require(Date() < deadline, "waited for \(what)")
      try? await Task.sleep(nanoseconds: 5_000_000)
    }
  }

  func run(_ mode: String) async {
    func window() -> ExactWindow? {
      NSApp.windows.lazy.compactMap { $0 as? ExactWindow }.first {
        $0.windowController?.document != nil
      }
    }
    await until("a document") { window() != nil }
    let window = window()!
    let document = window.windowController!.document as! NSDocument
    func find(_ view: NSView) -> NSTextView? {
      view as? NSTextView ?? view.subviews.lazy.compactMap(find).first
    }
    await until("an editor") { find(window.contentView!) != nil }
    let editor = find(window.contentView!)!
    func saved(_ url: URL) -> String {
      (try? String(contentsOf: url.appendingPathComponent("text.txt"), encoding: .utf8)) ?? ""
    }
    let opened = document.fileURL.map(saved) ?? ""
    await until("the saved text") { editor.string == opened }
    _ = window.makeFirstResponder(editor)
    func type(_ text: String) {
      editor.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func save() {
      let file = NSApp.mainMenu!.items.first { $0.submenu?.title == "File" }!
      let item = file.submenu!.items.first { $0.action == #selector(NSDocument.save(_:)) }!
      require(item.keyEquivalent == "s")
      require(NSApp.sendAction(item.action!, to: document, from: item))
    }
    func audio(_ url: URL) -> [String] {
      let path = url.appendingPathComponent("media/audio.m4a").path
      let facts = try! files.attributesOfItem(atPath: path)
      return [FileAttributeKey.systemFileNumber, .modificationDate].map { "\(facts[$0]!)" }
    }

    switch mode {
    case "save":
      require(!document.isDocumentEdited && document.fileURL == nil)
      let url = home.appendingPathComponent("One.lesson")
      type("A")
      await until("an unsaved edit") { document.isDocumentEdited }
      await withCheckedContinuation { done in
        document.save(to: url, ofType: document.fileType!, for: .saveAsOperation) { error in
          require(error == nil, String(describing: error))
          done.resume()
        }
      }
      require(saved(url) == "A" && !document.isDocumentEdited)
      require(window.title == "One" && window.representedURL == url)
      let first = audio(url)

      // Revision AB is still being written when C arrives.
      try! files.createDirectory(at: hold, withIntermediateDirectories: true)
      type("B")
      save()
      await until("a slow save") {
        files.fileExists(atPath: hold.appendingPathComponent("writing").path)
      }
      type("C")
      // A second Save must leave the main thread free while the first one writes.
      save()
      try! await Task.sleep(nanoseconds: 100_000_000)
      require(saved(url) == "A")
      let slow = document.fileModificationDate
      try! files.moveItem(at: hold, to: home.appendingPathComponent("released"))
      var between: [String] = []
      await until("both saves") {
        if document.fileModificationDate != slow, between.isEmpty {
          between = [saved(url), "\(document.isDocumentEdited)"]
        }
        return saved(url) == "ABC" && !document.isDocumentEdited
      }
      require(between == ["AB", "true"], "after the slow save: \(between)")
      require(audio(url) == first, "rewrote the audio")

      // Another name gets files of its own.
      let copy = home.appendingPathComponent("Two.lesson")
      await withCheckedContinuation { done in
        document.save(to: copy, ofType: document.fileType!, for: .saveAsOperation) { _ in
          done.resume()
        }
      }
      require(saved(copy) == "ABC" && audio(copy)[0] != first[0] && audio(url) == first)
      exit(0)
    case "close":
      type("D")
      window.performClose(nil)
    case "quit":
      // In one turn, as a keystroke and Command-Q can be, and outside the main queue that Swift needs.
      RunLoop.main.perform {
        MainActor.assumeIsolated {
          type("E")
          NSApp.terminate(nil)
        }
      }
    case "untitled":
      type("F")
      window.performClose(nil)
      await until("a question") { window.attachedSheet != nil }
      require(window.isVisible && document.isDocumentEdited)
      exit(0)
    default:
      break
    }
  }
}
