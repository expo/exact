import Foundation
import ImageIO

/// URLSession validates one pixel off the UI thread. The loader decodes the displayed size.
final class SourcePictures {
  private let lock = NSLock()
  private var bytes: [String: Data] = [:]

  private final class Entry {
    weak var store: SourcePictures?
    let key = "picture:" + UUID().uuidString

    init(_ store: SourcePictures, _ data: Data) {
      self.store = store
      store.lock.withLock { store.bytes[key] = data }
    }

    deinit {
      guard let store else { return }
      store.lock.withLock { store.bytes[key] = nil }
    }
  }

  func receive(_ request: UnsafeMutableRawPointer) -> ((Data) -> Data?)? {
    guard exact_request_picture(request, nil, { _ in }) else { return nil }
    return { [self] data in
      guard let source = ImagePixels.source(data),
        CGImageSourceGetStatus(source) == .statusComplete,
        CGImageSourceGetType(source) as String? != "public.svg-image",
        let (_, size) = try? ImagePixels.decode(source, limit: { _ in 1 })
      else { return nil }
      let entry = Entry(self, data)
      exact_request_picture(request, Unmanaged.passRetained(entry).toOpaque()) {
        Unmanaged<Entry>.fromOpaque($0!).release()
      }
      return Data(
        #"{"src":"\#(entry.key)","width":\#(Int(size.width)),"height":\#(Int(size.height))}"#.utf8)
    }
  }

  func read(_ key: String) -> Data? {
    key.hasPrefix("picture:") ? lock.withLock { bytes[key] } : nil
  }

  func expired(_ key: String) -> Bool { key.hasPrefix("picture:") && read(key) == nil }
}
