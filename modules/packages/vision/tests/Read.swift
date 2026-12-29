@_spi(Picker) import ExactAppModules
import ExactModules
import Foundation

@main struct Read {
  @MainActor static func main() async throws {
    let host = ExactSDKHost()
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1,
      origin: .app, userActivation: false, foreground: true)
    let module = ExactVisionModule(context: ExactModuleContext())
    host.begin(call) { true }
    host.bind(module.context, call, grants: ["fs.read app:/tmp/labels"])
    defer { host.close() }
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    #if os(macOS)
      let home = FileManager.default.temporaryDirectory.appendingPathComponent(
        Bundle.main.bundleIdentifier!)
      let tmp = home
      try FileManager.default.createDirectory(at: home, withIntermediateDirectories: false)
      defer { try? FileManager.default.removeItem(at: home) }
    #else
      let home = URL(fileURLWithPath: NSHomeDirectory())
      let tmp = home.appendingPathComponent("tmp")
    #endif
    let batch = home.appendingPathComponent("tmp/picked/batch")
    try FileManager.default.createDirectory(at: batch, withIntermediateDirectories: true)
    let prefix = "app:/tmp/picked/batch/"
    for file in [
      "qr.png", "rotated.png", "ean.png", "line.png", "wall.png", "Read.swift", "faces.jpg",
      "raised.jpg", "half.jpg",
    ] {
      try FileManager.default.copyItem(
        at: root.appendingPathComponent(file), to: batch.appendingPathComponent(file))
      host.registerPickedFiles(batch, paths: [(prefix + file, "png")], remove: { _ in })
    }
    func codes(_ file: String, _ formats: [String]? = ["qr_code", "ean_13"]) async throws
      -> DetectedBarcodes
    {
      try await module.detectBarcodes(
        context: call, args: .init(image: prefix + file, formats: formats))
    }
    let folder = tmp.appendingPathComponent("labels")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    try FileManager.default.copyItem(
      at: root.appendingPathComponent("qr.png"), to: folder.appendingPathComponent("qr.png"))
    let granted = try await module.detectBarcodes(
      context: call, args: .init(image: "app:/tmp/labels/qr.png", formats: nil))
    let qr = try await codes("qr.png", [])
    let offMain = try await module.scan(prefix + "qr.png", call) { _ in !Thread.isMainThread }
    precondition(offMain)
    do {
      _ = try await codes("missing", ["qr_code", "unknown"])
      fatalError("accepted unknown format")
    } catch ModuleCallError.custom("NotSupportedError", _) {}
    let rotated = try await codes("rotated.png")
    for page in [qr, rotated, granted] {
      precondition(page.width == 560 && page.height == 400 && page.barcodes.count == 1)
      let code = page.barcodes[0]
      precondition(code.rawValue == "EXACT-42" && code.format == "qr_code")
      let box = code.boundingBox
      precondition(abs(box.x - 70) < 4 && abs(box.y - 70) < 4 && abs(box.width - 210) < 4)
    }
    let blank = try await codes("wall.png")
    precondition(blank.barcodes.isEmpty && blank.width == 4096 && blank.height == 512)
    let ean = try await codes("ean.png")
    precondition(ean.barcodes.count == 1 && ean.barcodes[0].rawValue == "5901234123457")
    precondition(ean.barcodes[0].format == "ean_13")
    let excluded = try await codes("qr.png", ["ean_13"])
    precondition(excluded.barcodes.isEmpty)
    let page = try await module.detectText(context: call, args: .init(image: prefix + "line.png"))
    precondition(page.lines.count == 1 && page.lines[0].rawValue == "1234567890")
    precondition(page.width == 660 && page.height == 160 && page.lines[0].boundingBox.width > 400)
    // A PNG decoder ignores bytes after the picture, so only the limit can refuse the second size.
    let large = folder.appendingPathComponent("large.png")
    try FileManager.default.copyItem(at: root.appendingPathComponent("qr.png"), to: large)
    let tail = try FileHandle(forWritingTo: large)
    defer { try? tail.close() }
    try tail.truncate(atOffset: 50 * 1024 * 1024)
    let allowed = try await module.scan("app:/tmp/labels/large.png", call) { $0.width }
    precondition(allowed == 560)
    try tail.truncate(atOffset: 50 * 1024 * 1024 + 1)

    func faces(_ file: String, _ limit: Int64? = nil) async throws -> DetectedFaces {
      try await module.detectFaces(
        context: call, args: .init(image: prefix + file, maxDetectedFaces: limit))
    }
    let two = try await faces("faces.jpg")
    precondition(two.width == 700 && two.height == 480 && two.faces.count == 2)
    let (front, turned) = (two.faces[0], two.faces[1])
    precondition(front.boundingBox.x > 350 && turned.boundingBox.x + turned.boundingBox.width < 300)
    precondition(abs(front.pose.yaw) < 10 && abs(front.pose.pitch) < 10)
    precondition(abs(turned.pose.yaw - 40) < 10)
    let largest = try await faces("faces.jpg", 1)
    precondition(largest.faces.count == 1 && largest.faces[0].boundingBox.x > 350)
    let raised = try await faces("raised.jpg").faces[0].pose
    precondition(abs(raised.pitch - 20) < 8 && abs(raised.roll - 20) < 8)
    let half = try await faces("half.jpg")
    let edge = half.faces[0].boundingBox
    precondition(half.faces.count == 1 && edge.x < half.width - 50)
    precondition(edge.x + edge.width > half.width + 10)
    let nobody = try await faces("wall.png")
    precondition(nobody.faces.isEmpty && nobody.width == 4096)
    #if targetEnvironment(simulator)
      precondition(two.faces.allSatisfy { $0.landmarks.isEmpty && $0.faceCaptureQuality == nil })
    #else
      func center(_ mark: FaceLandmark) -> VisionPoint {
        let count = Double(mark.locations.count)
        return VisionPoint(
          x: mark.locations.map(\.x).reduce(0, +) / count,
          y: mark.locations.map(\.y).reduce(0, +) / count)
      }
      precondition(front.landmarks.map(\.type) == [.eye, .eye, .mouth, .nose])
      for (mark, drawn) in zip(front.landmarks, [(466, 218), (534, 218), (500, 291), (500, 245)]) {
        let point = center(mark)
        precondition(abs(point.x - Double(drawn.0)) < 12 && abs(point.y - Double(drawn.1)) < 12)
      }
      precondition(two.faces.allSatisfy { (0.01...1).contains($0.faceCaptureQuality ?? 0) })
    #endif
    do {
      _ = try await faces("missing", 0)
      fatalError("accepted no faces")
    } catch ModuleCallError.invalidArgument("maxDetectedFaces", _) {}

    for (image, expected) in [
      (prefix + "Read.swift", "InvalidStateError"),
      (prefix + "missing", "NotFoundError"), ("app:/tmp/labels2/photo", "NotAllowedError"),
      ("app:/tmp/labels/missing", "NotFoundError"),
      ("app:/tmp/labels/../labels2/photo", "NotAllowedError"),
      ("app:/tmp/labels/large.png", "InvalidStateError"),
    ] {
      do {
        _ = try await module.detectText(context: call, args: .init(image: image))
        fatalError(image)
      } catch ModuleCallError.custom(let code, _) { precondition(code == expected) }
    }
  }
}
