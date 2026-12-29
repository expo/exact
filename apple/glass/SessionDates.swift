import UIKit

typealias CategorySnapshot = DateMetrics
typealias SessionButtonSnapshot = ButtonTextSizes

@MainActor func buttonCapture(_ raw: UnsafeMutableRawPointer) throws -> ButtonEnvironment.Capture? {
  var tags: [String] = []
  var mask: UInt32 = 0
  let read = withUnsafeMutablePointer(to: &tags) { storage in
    exact_session_date_languages(raw, &mask, storage) { context, bytes, count in
      let tag = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
      context!.assumingMemoryBound(to: [String].self).pointee.append(tag)
    }
  }
  guard read else {
    throw NSError(domain: stringBytes { exact_session_error(raw, $0) }, code: 1)
  }
  guard !tags.isEmpty else { return nil }
  let limits = (1..<UInt32.bitWidth).filter { mask & (1 << $0) != 0 }.map(UInt32.init)
  return { [tags] traits, symbols in
    ButtonTextSizes(traits: traits, limits: limits) {
      DateMetrics(faces: [:], traits: $0, symbols: symbols, languages: tags)
    }
  }
}
