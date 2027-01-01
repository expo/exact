import AppIntents
import AppKit

/// A row of the local collection, as a person chooses it in Shortcuts.
struct CollectionRow: AppEntity {
  static let typeDisplayRepresentation: TypeDisplayRepresentation = "ROW"
  static let defaultQuery = CollectionRowQuery()
  let id: String
  let title: String
  let detail: String?

  var displayRepresentation: DisplayRepresentation {
    guard let detail else { return DisplayRepresentation(title: "\(title)") }
    return DisplayRepresentation(title: "\(title)", subtitle: "\(detail)")
  }
}

/// Reads what the collection's writer keeps, so it needs no open window.
struct CollectionRowQuery: EntityStringQuery {
  func entities(for identifiers: [String]) async throws -> [CollectionRow] {
    let wanted = Set(identifiers.map { Data($0.utf8) })
    return await rows { wanted.contains(Data($0.id.utf8)) }
  }

  func entities(matching text: String) async throws -> [CollectionRow] {
    await rows {
      $0.title.localizedStandardContains(text)
        || $0.detail?.localizedStandardContains(text) == true
    }
  }

  func suggestedEntities() async throws -> [CollectionRow] { await rows { _ in true } }

  private func rows(_ included: (CollectionRow) -> Bool) async -> [CollectionRow] {
    await keptCollectionRows().compactMap { row in
      row.title.map { CollectionRow(id: row.id, title: $0, detail: row.detail) }
    }
    .filter(included)
    .sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
  }
}

struct OpenCollectionRow: OpenIntent {
  static let title: LocalizedStringResource = "OPEN"
  @Parameter(title: "ROW") var target: CollectionRow

  @MainActor func perform() async throws -> some IntentResult {
    // A saved shortcut can name a row that was deleted after the person chose it.
    guard let app = NSApp.delegate as? ExactMacAppDelegate else { throw RefusedRowAddress() }
    try await openCollectionRow(app, target.id, spotlight: false).value
    return .result()
  }
}

struct RefusedRowAddress: Error, CustomLocalizedStringResourceConvertible {
  var localizedStringResource: LocalizedStringResource {
    "The app could not open this item's address."
  }
}

struct MissingCollectionRow: Error, CustomLocalizedStringResourceConvertible {
  var localizedStringResource: LocalizedStringResource {
    "This item is no longer available. Choose another item."
  }
}
