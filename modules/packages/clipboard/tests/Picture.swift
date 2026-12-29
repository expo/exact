import AppKit
import ExactAppModules
import ExactModules
import ImageIO

@main
struct Picture {
  @MainActor static func main() async throws {
    if CommandLine.arguments.count == 3 {
      let board = NSPasteboard(name: .init(CommandLine.arguments[1]))
      let badge = CommandLine.arguments[2] == "badge.png"
      guard let data = board.data(forType: .png),
        let source = CGImageSourceCreateWithData(data as CFData, nil),
        CGImageSourceGetType(source) == "public.png" as CFString,
        let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
        info[kCGImagePropertyGPSDictionary] == nil,
        data.range(of: Data("private note".utf8)) == nil,
        data.range(of: Data("taken at home".utf8)) == nil,
        let bitmap = NSBitmapImageRep(data: data),
        bitmap.pixelsWide == (badge ? 2 : 16), bitmap.pixelsHigh == (badge ? 1 : 32),
        let red = bitmap.colorAt(x: 0, y: 0),
        red.redComponent > 0.9, red.greenComponent < 0.1, red.blueComponent < 0.1
      else { throw ClipboardPicture.invalid }
      return
    }
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let bundle = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
      .appendingPathComponent("image")
    let home = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let tmp = home.appendingPathComponent("tmp")
    try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: home) }
    let files = ExactAppFiles(home: home.path, mac: nil)
    func read(_ name: String) throws -> Data {
      try ClipboardPicture.read(name, files: files, bundle: bundle)
    }
    try await checkWrites(board, png: ClipboardPicture.png(read("assets/badge.png")))
    for name in ["badge.png", "photo.jpg", "turned.png"] {
      let data = try read("./assets/" + name)
      try data.write(to: tmp.appendingPathComponent(name))
      let png = try ClipboardPicture.png(read("app:/tmp/" + name))
      try putPicture(png, on: board)
      let reader = Process()
      reader.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
      reader.arguments = [board.name.rawValue, name]
      try reader.run()
      reader.waitUntilExit()
      precondition(reader.terminationStatus == 0, name)
    }
    try FileManager.default.createSymbolicLink(
      at: tmp.appendingPathComponent("link"),
      withDestinationURL: bundle.appendingPathComponent("assets/badge.png"))
    for name in [
      "app:/tmp/link", "app:/tmp/../tmp/badge.png", "assets/../assets/badge.png",
      "file:///tmp/picture", "/etc/hosts", "https://example.org/a.jpg",
    ] {
      do {
        _ = try read(name)
        fatalError(name)
      } catch ModuleCallError.custom(code: "UNREADABLE_SOURCE", message: _) {}
    }
    let large = tmp.appendingPathComponent("large")
    try Data().write(to: large)
    let handle = try FileHandle(forWritingTo: large)
    try handle.truncate(atOffset: (64 << 20) + 1)
    try handle.close()
    do {
      _ = try read("app:/tmp/large")
      fatalError("Oversized file accepted")
    } catch ModuleCallError.custom(code: "PAYLOAD_TOO_LARGE", message: _) {}

    // Give the JPEG frame 8000 rows and 8001 columns.
    var wide = try read("assets/photo.jpg")
    let frame = wide.range(of: Data([0xff, 0xc0]))!.lowerBound
    wide.replaceSubrange((frame + 5)..<(frame + 9), with: [31, 64, 31, 65])
    do {
      _ = try ClipboardPicture.png(wide)
      fatalError("Oversized image accepted")
    } catch ModuleCallError.custom(code: "PAYLOAD_TOO_LARGE", message: _) {}
    do {
      _ = try ClipboardPicture.png(Data([0]))
      fatalError("Damaged picture accepted")
    } catch ModuleCallError.custom(code: "INVALID_IMAGE", message: _) {}
  }

  @MainActor static func checkWrites(_ board: NSPasteboard, png: Data) async throws {
    let context = ExactModuleContext()
    let writer = ExactClipboardModule(context: context)
    func call(_ foreground: Bool) -> CallContext {
      CallContext(
        sessionId: 1, generation: 2, owner: 1, requestId: 1, origin: .userGesture,
        userActivation: true, foreground: foreground)
    }
    let item = ClipboardItem(text: "old", type: "x-exact/card", data: "private")
    try writer.write([item], for: call(true), to: board, active: true)
    let args = ExactClipboard_WriteImageArgs(source: "assets/badge.png")
    enum Case: CaseIterable { case background, inactive, expired, cancelled, newer, success }
    for test in Case.allCases {
      var active = true
      context.isLive = { true }
      let task = Task { @MainActor in
        try await writer.writeImage(
          context: call(test != .background), args: args, to: board,
          active: { active }
        ) { source in
          precondition(source == args.source)
          switch test {
          case .inactive: active = false
          case .expired: context.isLive = { false }
          case .cancelled: withUnsafeCurrentTask { $0?.cancel() }
          case .newer:
            board.clearContents()
            precondition(board.setString("new", forType: .string))
          default: break
          }
          return png
        }
      }
      do {
        try await task.value
        precondition(test == .success, "unexpected write: \(test)")
        precondition(writer.copy == nil && board.data(forType: .png) == png)
        return
      } catch is CancellationError {
        precondition(test == .cancelled)
      } catch ModuleCallError.declaredRefusal {
        precondition(test != .cancelled && test != .success)
      }
      precondition(board.string(forType: .string) == (test == .newer ? "new" : "old"))
      precondition(writer.copy?.items == [item])
    }
  }
}
