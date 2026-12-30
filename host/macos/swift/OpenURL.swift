// A partial URL cannot outlive the acknowledged batch (LLP 1258.001 D3).
struct MacURLCommand {
  private var text = ""
  private var receiver: UInt32?

  @MainActor mutating func consume(_ host: SessionView, _ kind: UInt32, _ arg: UInt32) -> Bool {
    switch kind {
    case 57:
      text = ""
      receiver = arg
    case 58:
      guard receiver != nil, let scalar = Unicode.Scalar(arg) else {
        receiver = nil
        return true
      }
      text.unicodeScalars.append(scalar)
    case 59:
      guard let id = receiver else { return true }
      receiver = nil
      guard !host.retired, arg <= 1, id != 0 || arg == 0 else { return true }
      let url =
        text.unicodeScalars.contains { $0.properties.generalCategory == .control }
        ? nil : appleCommandURL(text, in: Bundle.main.infoDictionary ?? [:], query: arg == 1)
      if id != 0 {
        answerMacURL(host, id, url, arg == 1)
      } else if let url {
        if !host.externalLinks.open(url) { NSLog("No app opened the requested URL.") }
      } else {
        NSLog("Exact refused an invalid or unsupported URL.")
      }
    default:
      receiver = nil
      return false
    }
    return true
  }
}
