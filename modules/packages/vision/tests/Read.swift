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
    let home = FileManager.default.temporaryDirectory.appendingPathComponent(
      Bundle.main.bundleIdentifier!)
    try FileManager.default.createDirectory(at: home, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: home) }
    let batch = home.appendingPathComponent("tmp/picked/batch")
    try FileManager.default.createDirectory(at: batch, withIntermediateDirectories: true)
    let prefix = "app:/tmp/picked/batch/"
    for file in ["qr.png", "rotated.png", "ean.png", "line.png", "wall.png", "Read.swift"] {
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
    let folder = home.appendingPathComponent("labels")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    try FileManager.default.copyItem(
      at: root.appendingPathComponent("qr.png"), to: folder.appendingPathComponent("qr.png"))
    let granted = try await module.detectBarcodes(
      context: call, args: .init(image: "app:/tmp/labels/qr.png", formats: nil))
    let qr = try await codes("qr.png", [])
    let offMain = try await module.scan(prefix + "qr.png", call) { _ in !Thread.isMainThread }
    precondition(offMain)
    do {
      _ = try await codes("qr.png", ["qr_code", "unknown"])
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
    for (image, expected) in [
      (prefix + "Read.swift", "InvalidStateError"),
      (prefix + "missing", "NotFoundError"), ("app:/tmp/labels2/photo", "NotAllowedError"),
      ("app:/tmp/labels/missing", "NotFoundError"),
    ] {
      do {
        _ = try await module.detectText(context: call, args: .init(image: image))
        fatalError(image)
      } catch ModuleCallError.custom(let code, _) { precondition(code == expected) }
    }
  }
}
