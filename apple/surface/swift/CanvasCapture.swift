import Foundation
import ImageIO

/// The texture is borrowed until the callback returns on the surface's frame thread.
private struct CanvasPixels {
  let width: Int
  let height: Int
  let bytes: Data

  func save(_ path: String, _ files: ExactAppFiles, _ size: CGSize, _ clip: CGRect?) throws
    -> String
  {
    let info =
      CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
    guard let provider = CGDataProvider(data: bytes as CFData),
      let image = CGImage(
        width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: info),
        provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    else { throw CocoaError(.fileWriteUnknown) }
    let picture: CGImage
    if let clip {
      func pixels(_ value: CGFloat, _ length: CGFloat, _ count: Int) -> CGFloat {
        (value * CGFloat(count) / length).rounded()
      }
      let w = max(1, pixels(clip.width, size.width, width))
      let h = max(1, pixels(clip.height, size.height, height))
      let x = min(CGFloat(width) - w, pixels(clip.minX, size.width, width))
      let y = min(CGFloat(height) - h, pixels(clip.minY, size.height, height))
      guard let crop = image.cropping(to: CGRect(x: x, y: y, width: w, height: h))
      else { throw CocoaError(.fileWriteUnknown) }
      picture = crop
    } else {
      picture = image
    }
    let png = NSMutableData()
    guard let output = CGImageDestinationCreateWithData(png, "public.png" as CFString, 1, nil)
    else { throw CocoaError(.fileWriteUnknown) }
    CGImageDestinationAddImage(output, picture, nil)
    guard CGImageDestinationFinalize(output) else { throw CocoaError(.fileWriteUnknown) }
    try files.writePicture(png as Data, path)
    return "\(picture.width)\n\(picture.height)\n\n"
  }
}

extension ExactAppFiles {
  /// Resolve each directory relative to its parent, without following a link out of the grant.
  /// A reader sees either the previous file or the complete PNG.
  fileprivate func writePicture(_ bytes: Data, _ path: String) throws {
    let root = try location(path)
    let flags = O_RDONLY | O_DIRECTORY | O_CLOEXEC
    var directory = Darwin.open(root.base, flags)
    guard directory >= 0 else { throw CocoaError(.fileWriteUnknown) }
    defer { close(directory) }
    let folders = root.under.split(separator: "/").map(String.init) + root.file.dropLast()
    for name in folders {
      guard mkdirat(directory, name, 0o700) == 0 || errno == EEXIST else {
        throw CocoaError(.fileWriteUnknown)
      }
      let next = openat(directory, name, flags | O_NOFOLLOW)
      guard next >= 0 else { throw CocoaError(.fileWriteNoPermission) }
      close(directory)
      directory = next
    }
    let temp = UUID().uuidString
    let fd = openat(directory, temp, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0o600)
    guard fd >= 0 else { throw CocoaError(.fileWriteUnknown) }
    do {
      let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
      try file.write(contentsOf: bytes)
      try file.close()
      guard renameat(directory, temp, directory, root.file.last!) == 0 else {
        throw CocoaError(.fileWriteUnknown)
      }
    } catch {
      unlinkat(directory, temp, 0)
      throw error
    }
  }
}

private final class CanvasRead {
  let finish: @MainActor (CanvasPixels?) -> Void
  init(_ finish: @escaping @MainActor (CanvasPixels?) -> Void) { self.finish = finish }
}

private func canvasPixels(_ token: UInt, _ w: UInt32, _ h: UInt32, _ bytes: UnsafePointer<UInt8>?) {
  let read = Unmanaged<CanvasRead>.fromOpaque(UnsafeRawPointer(bitPattern: token)!)
    .takeRetainedValue()
  let pixels = bytes.map {
    CanvasPixels(width: Int(w), height: Int(h), bytes: Data(bytes: $0, count: Int(w) * Int(h) * 4))
  }
  DispatchQueue.main.async { read.finish(pixels) }
}

@MainActor private final class CanvasCaptures {
  static let key = unsafeBitCast(CanvasCaptures.self, to: UnsafeRawPointer.self)
  var node: UInt32 = 0
  var sides: [CGFloat] = []
  var bytes: [UInt8] = []
  private let writer = DispatchQueue(label: "exact.canvas.png")
  private var next = 0
  private var issued = 0
  private var ready: [Int: () -> Void] = [:]

  func save(_ host: SessionView, _ path: String) {
    let id = node
    guard let owner = host.session, let generation = host.snapshot?.node(id)?.generation else {
      return
    }
    let index = issued
    issued += 1
    let live = { @MainActor [weak host] () -> SessionView? in
      guard let host, host.session == owner, host.snapshot?.node(id)?.generation == generation
      else { return nil }
      return host
    }
    let size = host.views[id]?.bounds.size ?? .zero
    let clip =
      sides.count == 4 ? CGRect(x: sides[0], y: sides[1], width: sides[2], height: sides[3]) : nil
    let files = SessionView.captureFiles
    // A later request can fail immediately or read from a faster surface. Queue writes in issuance order.
    let finish = { @MainActor [weak self] (picture: CanvasPixels?, failure: String) in
      guard let self else { return }
      self.ready[index] = { [writer = self.writer] in
        guard live() != nil else { return }
        writer.async {
          let value: String
          do {
            value = try picture?.save(path, files, size, clip) ?? "0\n0\n" + failure
          } catch {
            value = "0\n0\nUnknownError\nCould not save the PNG"
          }
          DispatchQueue.main.async { live()?.capturedCanvas(id, value + "\n" + path) }
        }
      }
      while let write = self.ready.removeValue(forKey: self.next) {
        self.next += 1
        write()
      }
    }
    guard
      SessionView.captureFolders.contains(where: {
        path.utf8.elementsEqual($0) || path.utf8.starts(with: $0 + [47])
      }), (try? files.location(path)) != nil
    else {
      return finish(nil, "NotAllowedError\nChoose an app file covered by fs.write")
    }
    guard let view = host.views[id] as? SurfaceView, view.window != nil, let handle = view.handle,
      size.width > 0, size.height > 0
    else {
      return finish(nil, "InvalidStateError\nThe canvas is not mounted or has no size")
    }
    if let clip,
      !(sides.allSatisfy(\.isFinite) && clip.size.width > 0 && clip.size.height > 0
        && CGRect(origin: .zero, size: size).contains(clip))
    {
      return finish(nil, "IndexSizeError\nThe clip must be inside the canvas")
    }
    // The command can drain before the host has sent the arguments for this turn.
    view.turned()
    let read = Unmanaged.passRetained(
      CanvasRead { finish($0, "UnknownError\nThe canvas could not be read") })
    if !exact_world_capture(handle, UInt(bitPattern: read.toOpaque()), canvasPixels) {
      read.release()
      finish(nil, "InvalidStateError\nThe surface has ended")
    }
  }
}

@MainActor func canvasCommand(_ host: SessionView, _ kind: UInt32, _ arg: UInt32) {
  let key = CanvasCaptures.key
  let requests: CanvasCaptures
  if let current = objc_getAssociatedObject(host, key) as? CanvasCaptures {
    requests = current
  } else {
    requests = CanvasCaptures()
    objc_setAssociatedObject(host, key, requests, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  switch kind {
  case 122, 127:
    requests.node = arg
    requests.sides.removeAll()
    requests.bytes.removeAll()
  case 123...126: requests.sides.append(CGFloat(Float(bitPattern: arg)))
  case 128:
    var word = arg.littleEndian
    withUnsafeBytes(of: &word) { requests.bytes.append(contentsOf: $0) }
  case 129: requests.save(host, String(decoding: requests.bytes.prefix(Int(arg)), as: UTF8.self))
  default: break
  }
}
