@_spi(Picker) import ExactAppModules
import ExactModules
import Foundation
import ImageIO

extension ExactVisionModule {
  func cropImage(context call: CallContext, args: ExactVision_CropImageArgs) async throws -> String
  {
    var root = FileManager.default.temporaryDirectory
    #if os(macOS)
      root.appendPathComponent(Bundle.main.bundleIdentifier ?? UUID().uuidString)
    #endif
    let batch = root.appendingPathComponent("picked").appendingPathComponent(UUID().uuidString)
    let path = "app:/tmp/picked/\(batch.lastPathComponent)/crop.png"
    do {
      try await scan(args.image, call) { picture in
        let box = args.crop
        let right = box.x + box.width
        let bottom = box.y + box.height
        guard box.x >= 0, box.y >= 0, right > box.x, bottom > box.y,
          right <= picture.width, bottom <= picture.height
        else {
          throw ModuleCallError.invalidArgument(
            field: "crop", detail: "Choose a nonempty rectangle inside the upright picture.")
        }
        let rect = CGRect(x: box.x, y: box.y, width: box.width, height: box.height).integral
        guard let crop = picture.image.cropping(to: rect) else {
          throw CocoaError(.fileReadCorruptFile)
        }
        try FileManager.default.createDirectory(at: batch, withIntermediateDirectories: true)
        let url = batch.appendingPathComponent("crop.png")
        guard
          let destination = CGImageDestinationCreateWithURL(
            url as CFURL, "public.png" as CFString, 1, nil)
        else {
          throw CocoaError(.fileWriteUnknown)
        }
        CGImageDestinationAddImage(destination, crop, nil)
        guard CGImageDestinationFinalize(destination) else { throw CocoaError(.fileWriteUnknown) }
      }
      try context.registerPickedFiles(batch, paths: [(path, "png")], for: call)
      return path
    } catch {
      try? FileManager.default.removeItem(at: batch)
      throw error
    }
  }
}
