import Foundation

struct HeaderSecrets {
  let seal: String
  var reader: UnsafeMutableRawPointer?
  var values: [String: String] = [:]

  private func permits(_ name: String, at url: URL) -> Bool {
    guard url.scheme?.lowercased() == "https", url.user == nil, url.password == nil else {
      return false
    }
    return headerOrigins().contains { key, address in
      guard key == name, let origin = URL(string: address), let host = origin.host else {
        return false
      }
      return url.host?.lowercased() == host.lowercased()
        && (url.port ?? 443) == (origin.port ?? 443)
    }
  }

  mutating func fill(_ headers: inout [(String, String)], at url: URL) -> String? {
    for i in headers.indices where headers[i].1.contains("\u{1}") {
      let (header, template) = headers[i]
      var parts = template.components(separatedBy: "\u{1}")
      let invalid =
        "the header `\(header)` carries a credential handle this session did not seal, so nothing was sent"
      guard !seal.isEmpty, parts.count % 2 == 1 else { return invalid }
      for j in stride(from: 1, to: parts.count, by: 2) {
        guard parts[j].hasPrefix(seal) else { return invalid }
        let name = String(parts[j].dropFirst(seal.count))
        guard permits(name, at: url) else { return invalid }
        let label = "the kept secret `\(name)` its header `\(header)` names"
        if values[name] == nil {
          if reader == nil, let app = Bundle.main.bundleIdentifier {
            reader = exact_header_open(app)
          }
          let unavailable = "\(label) is unavailable, so nothing was sent"
          guard let reader else { return unavailable }
          var count = 0
          if let bytes = exact_header_read(reader, name, &count) {
            values[name] = String(
              decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
          } else if count != 0 {
            return unavailable
          }
        }
        guard let value = values[name] else { return "\(label) is absent, so nothing was sent" }
        guard !value.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
        else { return "\(label) cannot be a header value, so nothing was sent" }
        parts[j] = value
      }
      headers[i].1 = parts.joined()
    }
    return nil
  }
}
