import Foundation
import UniformTypeIdentifiers

/// The parts of one share, for an app whose `share_target` names an address or a title.
struct SharePage {
  var url = ""
  var title = ""
  var text = ""

  /// Each part follows a NUL. Query.swift reads them.
  var record: String { "\0\(url)\0\(title)\0\(text)" }

  /// Nil when the share holds nothing that the app asked for, or a link that is no web address.
  init?(_ item: NSExtensionItem, parts: [String]) async {
    let takesURL = parts.contains("url")
    let providers = item.attachments ?? []
    func holds(_ provider: NSItemProvider, _ type: UTType) -> Bool {
      provider.hasItemConformingToTypeIdentifier(type.identifier)
    }
    func load(_ provider: NSItemProvider?, _ type: UTType) async -> NSSecureCoding? {
      try? await provider?.loadItem(forTypeIdentifier: type.identifier)
    }
    title = item.attributedTitle?.string ?? ""
    let link = providers.first { holds($0, .url) }
    if takesURL, let link {
      guard let address = Self.address(await load(link, .url)) else { return nil }
      url = address
    }
    if parts.contains("text") {
      let texts = providers.filter { holds($0, .plainText) && !(takesURL && holds($0, .url)) }
      guard texts.count < 2 else { return nil }
      if let provider = texts.first {
        guard let shared = ShareInbox.text(await load(provider, .plainText)) else { return nil }
        text = shared
      } else if url.isEmpty {
        text = item.attributedContentText?.string ?? ""
      }
    }
    title = parts.contains("title") ? Self.shortened(title) : ""
    // A title names a link or a text. It is a share of its own only for an app that takes no other.
    guard !url.isEmpty || !text.isEmpty || (parts == ["title"] && !title.isEmpty) else {
      return nil
    }
  }

  /// An http or https address without a user name or password, spelled as it was shared.
  static func address(_ value: Any?) -> String? {
    let shared =
      value as? URL ?? (value as? Data).flatMap { URL(dataRepresentation: $0, relativeTo: nil) }
    guard let url = shared?.absoluteURL, let scheme = url.scheme?.lowercased(),
      ["http", "https"].contains(scheme), url.host != nil, url.user == nil, url.password == nil
    else { return nil }
    return url.absoluteString
  }

  /// At most 4,096 UTF-16 units, and no part of a character.
  static func shortened(_ title: String) -> String {
    var kept = ""
    var units = 0
    for character in title where character != "\0" {
      units += character.utf16.count
      if units > 4096 { break }
      kept.append(character)
    }
    return kept
  }
}
