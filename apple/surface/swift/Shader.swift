/// The host sizes the drawable. The frame thread checks all arguments and publishes ShaderState.
@MainActor
struct ShaderPicture {
  private(set) var scale: CGFloat = 1

  static func matches(_ name: String) -> Bool { name.hasPrefix(SessionView.shaderPrefix) }

  mutating func bind(_ view: SurfaceView, _ args: UnsafePointer<UInt8>, _ count: Int) {
    guard view.isShader else { return }
    var bytes = UnsafeRawBufferPointer(start: args, count: count)
    // Args::read prefixes each field with its byte count.
    func field() -> UnsafeRawBufferPointer? {
      guard bytes.count >= 4 else { return nil }
      let size = Int(UInt32(littleEndian: bytes.loadUnaligned(as: UInt32.self)))
      guard size <= bytes.count - 4 else { return nil }
      defer { bytes = UnsafeRawBufferPointer(rebasing: bytes[(4 + size)...]) }
      return UnsafeRawBufferPointer(rebasing: bytes[4..<(4 + size)])
    }
    var opaque = true
    while let name = field(), let type = field(), let value = field() {
      if name.elementsEqual("alphaMode".utf8), type.elementsEqual("string".utf8) {
        opaque = !value.elementsEqual("premultiplied".utf8)
      }
      if name.elementsEqual("renderScale".utf8), type.elementsEqual("number".utf8), value.count == 8
      {
        let ratio = Double(bitPattern: UInt64(littleEndian: value.loadUnaligned(as: UInt64.self)))
        if ratio > 0, ratio <= 1 {
          scale = max(CGFloat(ratio), CGFloat(Float.leastNormalMagnitude))
        }
      }
    }
    view.shaderLayer?.isOpaque = opaque
  }

  func failed(_ view: SurfaceView, _ reason: String) {
    guard view.isShader else { return }
    view.shaderLayer?.isOpaque = false
    view.shaderLayer?.contents = nil
    if let data = try? JSONSerialization.data(withJSONObject: ["ready": false, "error": reason]) {
      view.onRecord?(String(decoding: data, as: UTF8.self))
    }
  }
}
