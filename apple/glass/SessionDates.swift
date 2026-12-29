import UIKit

@MainActor func buttonCapture(_ raw: UnsafeMutableRawPointer) throws -> ButtonEnvironment.Capture? {
  var tags: [String] = []
  let read = withUnsafeMutablePointer(to: &tags) { storage in
    exact_session_date_languages(raw, storage) { context, bytes, count in
      let tag = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
      context!.assumingMemoryBound(to: [String].self).pointee.append(tag)
    }
  }
  guard read else {
    throw NSError(domain: stringBytes { exact_session_error(raw, $0) }, code: 1)
  }
  guard !tags.isEmpty else { return nil }
  return { [tags] traits, symbols in
    DateMetrics(faces: [:], traits: traits, symbols: symbols, languages: tags)
  }
}
