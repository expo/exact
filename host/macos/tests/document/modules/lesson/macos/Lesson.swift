import AppKit
import ExactAppModules
import ExactModules

final class LessonModule: ExactModule, ExactDocumentWriter {
  private var text = ""
  private var document: NSDocument?

  func open(context: CallContext, args: LocalLesson_OpenArgs) async throws -> String {
    let saved = ProcessInfo.processInfo.environment["LESSON"].map(URL.init(fileURLWithPath:))
    if let saved {
      text = try String(contentsOf: saved.appending(path: "text.txt"), encoding: .utf8)
    }
    document = try self.context.openDocument(self, at: saved)
    return text
  }

  func edit(context: CallContext, args: LocalLesson_EditArgs) async throws -> String {
    text = args.text
    document?.updateChangeCount(.changeDone)
    return text
  }

  func snapshot() throws -> String { text }

  nonisolated func write(_ text: String, to package: ExactDocumentPackage) async throws {
    // The check holds a save open by creating this folder.
    let hold = FileManager.default.homeDirectoryForCurrentUser.appending(path: "hold")
    if FileManager.default.fileExists(atPath: hold.path) {
      try text.write(to: hold.appending(path: "writing"), atomically: true, encoding: .utf8)
      while FileManager.default.fileExists(atPath: hold.path) {
        try await Task.sleep(for: .milliseconds(5))
      }
    }
    try text.write(to: package.url.appending(path: "text.txt"), atomically: false, encoding: .utf8)
    if try !package.keep("media") {
      let media = package.url.appending(path: "media")
      try FileManager.default.createDirectory(at: media, withIntermediateDirectories: false)
      try Data(repeating: 7, count: 1 << 20).write(to: media.appending(path: "audio.m4a"))
    }
  }
}
