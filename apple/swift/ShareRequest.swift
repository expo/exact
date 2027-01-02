import Foundation

/// Present only complete requests from the acknowledged command drain (LLP 1258.001 D3).
struct AppleShareDecoder {
  struct Request {
    var origin: UInt32?
    var title = ""
    var text = ""
    var url = ""
    var pictures: [UInt32] = []
    var files = ShareFiles()
    var excerpt = ShareExcerpt()
    var preview = SharePreview()
    func initialItems() -> [Any]? {
      var items: [Any] = []
      if !text.isEmpty { items.append(excerpt.item(text)) }
      if !url.isEmpty {
        guard let address = URL(string: url), address.scheme != nil, !address.isFileURL else {
          return nil
        }
        items.append(address)
      }
      return items
    }
  }
  private var request: Request?
  private var ticket: UInt64?

  // A refusal can arrive without a start word. Keep its ticket outside the request.
  mutating func takeTicket() -> UInt64? {
    defer { ticket = nil }
    return ticket
  }

  mutating func read(_ kind: UInt32, _ arg: UInt32) -> Request? {
    switch kind {
    case 110: ticket = UInt64(arg)
    case 111: ticket = ticket.map { $0 | UInt64(arg) << 32 }
    case 10, 53:
      request = Request(origin: kind == 10 ? arg : nil)
    case 11...13:
      guard let scalar = Unicode.Scalar(arg) else {
        request = nil
        return nil
      }
      if kind == 11 {
        request?.title.unicodeScalars.append(scalar)
      } else if kind == 12 {
        request?.text.unicodeScalars.append(scalar)
      } else {
        request?.url.unicodeScalars.append(scalar)
      }
    case 14:
      request?.pictures.append(arg)
    case 132, 133:
      if request?.files.read(kind, arg) != true { request = nil }
    case 15:
      let next = request
      request = nil
      return arg == 1 ? next : nil
    default:
      request?.excerpt.read(kind, arg)
      request?.preview.read(kind, arg)
    }
    return nil
  }

  static func refused() {
    NSLog(
      "Share unavailable. Check the URL, picture, and presentation window. File paths require a grant."
    )
  }
}

extension AppleShareDecoder.Request {
  /// Keep the PNG in the provider so an interrupted transfer leaves no file behind.
  func png(_ data: Data, index: Int) -> NSItemProvider {
    let forbidden = CharacterSet(charactersIn: "/\\:*?\"<>|").union(.newlines)
    let trim = CharacterSet.whitespaces.union(CharacterSet(charactersIn: "."))
    var name = ""
    for scalar in title.unicodeScalars {
      if forbidden.contains(scalar) || scalar.properties.generalCategory == .control
        || scalar.properties.isBidiControl
      {
        continue
      }
      name.unicodeScalars.append(scalar)
      if name.utf8.count > 220 {
        name.removeLast()
        break
      }
    }
    name = name.trimmingCharacters(in: trim)
    if name.lowercased().hasSuffix(".png") { name.removeLast(4) }
    name = name.trimmingCharacters(in: trim)
    if name.isEmpty { name = "Image" }
    if index > 0 { name += " \(index + 1)" }
    let provider = NSItemProvider()
    provider.suggestedName = name + ".png"
    provider.registerDataRepresentation(forTypeIdentifier: "public.png", visibility: .all) {
      $0(data, nil)
      return nil
    }
    return provider
  }
}

extension Snapshot {
  /// What draws a box that has no view, in the order of `order`. A child with a view draws its
  /// own subtree. `paint` gives what a node draws beside its view, such as a border or a shadow.
  /// `order` is read last, because asking for a view can mount it.
  @MainActor func pictureParts<Part: AnyObject>(
    _ id: UInt32, in order: @autoclosure () -> [Part], view: (UInt32) -> Part?,
    paint: (UInt32) -> [Part]
  ) -> [Part] {
    guard node(id)?.kind == SceneKind.box.rawValue else { return [] }
    var parts = Set<ObjectIdentifier>()
    var pending = [id]
    while let next = pending.popLast() {
      parts.formUnion(paint(next).map { ObjectIdentifier($0) })
      if let view = view(next) {
        parts.insert(ObjectIdentifier(view))
      } else {
        pending += children(next)
      }
    }
    return order().filter { parts.contains(ObjectIdentifier($0)) }
  }
}
