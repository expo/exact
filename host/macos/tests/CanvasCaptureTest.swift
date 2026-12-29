import AppKit

class View { var bounds = CGRect(x: 0, y: 0, width: 2, height: 1) }

/// Complete the two reads backwards. The red line appears only after the host sends this turn's arguments.
final class SurfaceView: View {
  var reads: [() -> Void] = []
  var window: Int? = 1
  var handle: SurfaceView? { self }
  var red: UInt8 = 0
  func turned() { red = 255 }
}

func exact_world_capture(
  _ view: SurfaceView, _ token: UInt,
  _ receive: @escaping (UInt, UInt32, UInt32, UnsafePointer<UInt8>?) -> Void
) -> Bool {
  var bytes = [UInt8](repeating: 0, count: 32)
  bytes.replaceSubrange(24..<32, with: [0, 0, view.red, 255, 0, 0, view.red, 255])
  view.reads.append { receive(token, 4, 2, bytes) }
  return true
}

@main @MainActor final class SessionView: NSObject {
  static let captureFiles = ExactAppFiles(home: CommandLine.arguments[1], mac: nil)
  static let captureFolders = [Array("app:/tmp".utf8)]
  var session: Int? = 1
  var snapshot: SessionView? { self }
  var generation = 1
  func node(_ id: UInt32) -> SessionView? { id == 7 ? self : nil }
  let surface = SurfaceView()
  var views: [UInt32: View] { [7: surface] }
  var answers: [String] = []
  func capturedCanvas(_ id: UInt32, _ value: String) {
    precondition(id == 7)
    answers.append(value)
  }

  func save(_ path: String, x: Float? = nil) {
    canvasCommand(self, x == nil ? 119 : 114, 7)
    if let x {
      for (i, side) in [x, 0, 1, 1].enumerated() {
        canvasCommand(self, UInt32(i + 115), side.bitPattern)
      }
    }
    let bytes = Array(path.utf8) + [0, 0, 0]
    for i in stride(from: 0, to: path.utf8.count, by: 4) {
      let word = bytes[i..<i + 4].reversed().reduce(UInt32(0)) { ($0 << 8) | UInt32($1) }
      canvasCommand(self, 120, word)
    }
    canvasCommand(self, 121, UInt32(path.utf8.count))
  }

  static func main() throws {
    let host = SessionView()
    let first = "app:/tmp/ink/line.png"
    let second = "app:/tmp/é.png"
    let refused = "app:/cache/no.png"
    host.save(first)
    host.save(second, x: 1)
    host.save(refused)
    host.save(first, x: 2)
    host.save(first, x: .infinity)
    host.surface.bounds = .zero
    host.save(first)
    host.surface.bounds.size = CGSize(width: 2, height: 1)
    host.surface.window = nil
    host.save(first)
    for read in host.surface.reads.reversed() { read() }

    let deadline = Date().addingTimeInterval(10)
    while host.answers.count < 7 && Date() < deadline {
      _ = RunLoop.main.run(mode: .default, before: deadline)
    }
    let results = host.answers.map { $0.components(separatedBy: "\n") }
    precondition(results.map { $0[4] } == [first, second, refused, first, first, first, first])
    precondition(
      results.map { $0[2] } == [
        "", "", "NotAllowedError", "IndexSizeError", "IndexSizeError", "InvalidStateError",
        "InvalidStateError",
      ])
    precondition(captureFiles.url(refused) == nil)
    for (index, path) in [first, second].enumerated() {
      let data = try Data(contentsOf: captureFiles.url(path)!)
      let png = NSBitmapImageRep(data: data)!
      let width = index == 0 ? 4 : 2
      precondition(results[index].prefix(2) == [String(width), "2"])
      precondition(png.pixelsWide == width && png.pixelsHigh == 2)
      precondition(png.colorAt(x: 0, y: 0)!.alphaComponent == 0)
      let line = png.colorAt(x: width - 1, y: 1)!.usingColorSpace(.sRGB)!
      precondition(line.redComponent == 1 && line.blueComponent == 0 && line.alphaComponent == 1)
    }
  }
}
