import Foundation
import UniformTypeIdentifiers

extension LinkPhoto {
  static func saved(
    _ path: String, _ name: String, _ storage: ExactAppFiles, _ reads: [[UInt8]], _ remaining: Int
  ) -> LinkPhoto? {
    let bytes = path.utf8
    guard visible(name), name.utf8.count <= 255,
      bytes.starts(with: "app:/tmp/".utf8)
        || (bytes.starts(with: "app:/data/".utf8)
          && reads.contains { bytes.elementsEqual($0) || bytes.starts(with: $0 + [47]) }),
      let opened = try? storage.open(path),
      opened.info.st_size <= remaining
    else { return nil }

    // Clone the open descriptor. A download can replace the path during the drag.
    let manager = FileManager.default
    let directory = manager.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let copy = directory.appendingPathComponent(name)
    do {
      try manager.createDirectory(
        at: directory, withIntermediateDirectories: false,
        attributes: [.posixPermissions: 0o700])
    } catch { return nil }
    guard fclonefileat(opened.file.fileDescriptor, AT_FDCWD, copy.path, 0) == 0 else {
      try? manager.removeItem(at: directory)
      return nil
    }
    // A receiving app can open the file after the dragging session ends.
    DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + 3600) {
      try? FileManager.default.removeItem(at: directory)
    }
    return LinkPhoto(
      url: copy, path: path, size: Int(opened.info.st_size), name: name,
      type: UTType(filenameExtension: copy.pathExtension) ?? .data)
  }
}
