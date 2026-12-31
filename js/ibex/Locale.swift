import Foundation

// Locale.Language infers a script even when none was supplied. Keep the
// explicit subtags separate until a likely-subtag operation is requested.
@_cdecl("exact_locale_language")
public func localeLanguage(
  _ tag: UnsafePointer<CChar>, _ operation: UInt16,
  _ output: UnsafeMutablePointer<CChar>, _ capacity: Int
) -> Int {
  let text = String(cString: tag)
  let result: String
  switch operation {
  case 1: result = Locale.Language(identifier: text).maximalIdentifier
  case 2: result = Locale.Language(identifier: text).minimalIdentifier
  default: result = Locale(identifier: text).identifier(.bcp47)
  }
  return result.utf8CString.withUnsafeBufferPointer { bytes in
    guard bytes.count <= capacity else { return 0 }
    output.initialize(from: bytes.baseAddress!, count: bytes.count)
    return bytes.count - 1
  }
}
