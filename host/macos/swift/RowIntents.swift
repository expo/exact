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
    let wanted = Set(identifiers)
    return rows { wanted.contains($0.id) }
  }

  func entities(matching text: String) async throws -> [CollectionRow] {
    rows {
      $0.title.localizedStandardContains(text)
        || $0.detail?.localizedStandardContains(text) == true
    }
  }

  func suggestedEntities() async throws -> [CollectionRow] { rows { _ in true } }

  private func rows(_ included: (CollectionRow) -> Bool) -> [CollectionRow] {
    keptCollectionRows().compactMap { row in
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
    guard try await !CollectionRowQuery().entities(for: [target.id]).isEmpty,
      let app = NSApp.delegate as? ExactMacAppDelegate
    else { throw MissingCollectionRow() }
    app.openRow(target.id)
    return .result()
  }
}

struct MissingCollectionRow: Error, CustomLocalizedStringResourceConvertible {
  var localizedStringResource: LocalizedStringResource {
    "This item is no longer available. Choose another item."
  }
}
