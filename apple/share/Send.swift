import CryptoKit
import Foundation
import Security

/// The one request of a share. The build writes the origins and secrets that share.ts declares.
extension Controller {
  nonisolated static func send(_ reply: Data, _ deadline: ShareDeadline) async -> ShareAnswer? {
    guard let budget = deadline.budget(), let request = request(reply) else { return nil }
    let configuration = URLSessionConfiguration.ephemeral
    configuration.httpCookieStorage = nil
    configuration.urlCache = nil
    configuration.timeoutIntervalForResource = Double(budget) / 1000
    let session = URLSession(
      configuration: configuration, delegate: NoRedirects(), delegateQueue: nil)
    defer { session.invalidateAndCancel() }
    do {
      let (bytes, response) = try await session.bytes(for: request)
      guard let status = (response as? HTTPURLResponse)?.statusCode else { return nil }
      var body = Data()
      for try await byte in bytes {
        guard body.count < shareLimit else { return nil }
        body.append(byte)
      }
      return (UInt16(status), body)
    } catch {
      return nil
    }
  }

  /// Reads the URL and the header pairs, one per line, then an empty line and the body.
  private nonisolated static func request(_ reply: Data) -> URLRequest? {
    guard let end = reply.range(of: Data("\n\n".utf8)) else { return nil }
    let lines = String(decoding: reply[..<end.lowerBound], as: UTF8.self).components(
      separatedBy: "\n")
    guard lines.count % 2 == 1, let url = URL(string: lines[0]), admits(url) else { return nil }
    var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData)
    request.httpMethod = "POST"
    request.httpBody = Data(reply[end.upperBound...])
    request.setValue("text/plain;charset=UTF-8", forHTTPHeaderField: "content-type")
    for at in stride(from: 1, to: lines.count, by: 2) {
      guard let value = fill(lines[at + 1]) else { return nil }
      request.setValue(value, forHTTPHeaderField: lines[at])
    }
    return request
  }

  private nonisolated static func admits(_ url: URL) -> Bool {
    guard let parts = URLComponents(url: url, resolvingAgainstBaseURL: true),
      parts.user == nil, parts.password == nil,
      let scheme = parts.scheme?.lowercased(), let host = parts.encodedHost?.lowercased(),
      let origins = Bundle.main.object(forInfoDictionaryKey: "ExactShareOrigins") as? [String]
    else { return false }
    return origins.contains("\(scheme)://\(host):\(parts.port ?? (scheme == "https" ? 443 : 80))")
  }

  /// Puts a kept secret where a header names it. The handler never sees the value.
  private nonisolated static func fill(_ value: String) -> String? {
    var filled = ""
    var rest = value[...]
    while let open = rest.range(of: "{secret:") {
      guard let close = rest[open.upperBound...].firstIndex(of: "}"),
        let secret = secret(String(rest[open.upperBound..<close]))
      else { return nil }
      filled += rest[..<open.lowerBound] + secret
      rest = rest[rest.index(after: close)...]
    }
    return filled + rest
  }

  private nonisolated static func secret(_ name: String) -> String? {
    guard
      let names = Bundle.main.object(forInfoDictionaryKey: "ExactShareSecrets") as? [String],
      let service = Bundle.main.object(forInfoDictionaryKey: "ExactShareSecretService") as? String,
      names.contains(name)
    else { return nil }
    let sessions =
      Bundle.main.object(forInfoDictionaryKey: "ExactShareSession") as? [String: String]
    let text =
      if let slot = sessions?[name] { session(name, slot, service + "/credentials") } else {
        kept(name, service)
      }
    guard let text, !text.isEmpty,
      !text.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
    else { return nil }
    return text
  }

  /// The token of the app's own sign-in. The login's record names the slot that holds it. Only
  /// the app refreshes a token, so an expired one leaves the share to the app.
  private nonisolated static func session(
    _ name: String, _ slot: String, _ service: String
  ) -> String? {
    guard let record = kept("auth.session", service),
      let login = try? JSONSerialization.jsonObject(with: Data(record.utf8)) as? [String: Any],
      login["subject"] is String, login["access_secret"] as? String == name,
      let number = login["slot"] as? Int
    else { return nil }
    let end = login["expires_at"]
    if let end = end as? Double ?? (end as? [String: Any])?["secs"] as? Double,
      Date().timeIntervalSince1970 >= end
    {
      return nil
    }
    // The first line ties the token to this record. The app can write another login meanwhile.
    guard let lines = kept("\(slot)\(number)", service)?.split(separator: "\n", maxSplits: 1),
      lines.count == 2,
      lines[0]
        == SHA256.hash(data: Data("\(record)\n\(lines[1])".utf8))
        .map({ String(format: "%02x", $0) }).joined()
    else { return nil }
    return String(lines[1])
  }

  private nonisolated static func kept(_ name: String, _ service: String) -> String? {
    let query: [CFString: Any] = [
      kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: name,
      kSecUseDataProtectionKeychain: true, kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne,
    ]
    var found: CFTypeRef?
    guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess,
      let data = found as? Data
    else { return nil }
    return String(data: data, encoding: .utf8)
  }
}

/// A redirect answers the handler with its 3xx status. Following it could leave the origin.
private final class NoRedirects: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest
  ) async -> URLRequest? { nil }
}
