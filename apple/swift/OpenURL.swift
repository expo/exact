import UIKit

extension SessionView {
  @inline(__always) private func answerURL<T>(_: T, _: UInt32, _: Bool) {}

  // The acknowledged batch must contain one complete URL (LLP 1258.001 D3).
  @MainActor func openURLCommand(_ words: ArraySlice<(UInt32, UInt32)>) {
    openURLCommand(words, in: Bundle.main.infoDictionary ?? [:])
  }

  @MainActor func openURLCommand(_ words: ArraySlice<(UInt32, UInt32)>, in info: [String: Any]) {
    guard words.first?.0 == 57, let (end, query) = words.last, end == 59, query <= 1 else { return }
    var text = ""
    for (kind, value) in words.dropFirst().dropLast() {
      guard kind == 58, let scalar = Unicode.Scalar(value) else { return }
      text.unicodeScalars.append(scalar)
    }
    let url = Self.allowedURL(text, in: info, query: query == 1)
    if let receiver = words.first?.1, receiver != 0 {
      return answerURL(url, receiver, query == 1)
    }
    guard query == 0 else { return }
    guard let url else {
      NSLog("Exact refused the URL. Check the scheme against open_url.schemes in app.json.")
      return
    }
    // A URL can contain a token. Log only its scheme.
    let scheme = url.scheme ?? ""
    UIApplication.shared.open(url) { opened in
      if !opened {
        NSLog("No app opened the %@ URL. Install an app that handles that scheme.", scheme)
      }
    }
  }

  static func allowedURL(_ text: String, in info: [String: Any], query: Bool = false) -> URL? {
    if !query && text == "app-settings:" { return URL(string: UIApplication.openSettingsURLString) }
    return appleCommandURL(text, in: info, query: query)
  }
}
