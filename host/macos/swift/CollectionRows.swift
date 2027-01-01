import AppKit
import CoreSpotlight

/// A row that the collection's writer keeps for Spotlight and Shortcuts. A deleted row has no title.
struct KeptRow: Sendable {
  let id: String
  let title: String?
  let detail: String?
}

/// Call `read` with a receiver, and return the rows that it gets.
private func receiveRows<Result>(
  _ read: (UnsafeMutableRawPointer, @escaping ExactRow) -> Result
) -> (Result, [KeptRow]) {
  var rows: [KeptRow] = []
  let result = withUnsafeMutablePointer(to: &rows) { rows in
    read(rows) { rows, id, idCount, title, titleCount, detail, detailCount in
      func text(_ bytes: UnsafePointer<UInt8>?, _ count: Int) -> String? {
        bytes.map { String(decoding: UnsafeBufferPointer(start: $0, count: count), as: UTF8.self) }
      }
      rows!.assumingMemoryBound(to: [KeptRow].self).pointee.append(
        KeptRow(
          id: text(id, idCount)!, title: text(title, titleCount), detail: text(detail, detailCount))
      )
    }
  }
  return (result, rows)
}

func keptCollectionRows() -> [KeptRow] {
  receiveRows { exact_rows_read(macOriginDirectory().path, $0, $1) }.1
}

/// Called on the writer's thread after a commit that changed a row's label.
func collectionRowsChanged() {
  Task { @MainActor in
    guard let app = NSApp.delegate as? ExactMacAppDelegate else { return }
    await CollectionIndex.of(app)?.update()
  }
}

/// Gives the kept rows to Spotlight, and starts again after the change that it took last.
actor CollectionIndex: NSObject, CSSearchableIndexDelegate {
  private static let domain = "exact.rows"
  private let directory: String
  private let index = CSSearchableIndex.default()
  private var updating = false
  private var lost = false

  private init(_ directory: String) {
    self.directory = directory
    super.init()
    index.indexDelegate = self
  }

  /// A run on another folder than the app's own shows other rows, which stay out of Spotlight.
  @MainActor static func of(_ app: ExactMacAppDelegate) -> CollectionIndex? {
    let key = unsafeBitCast(CollectionIndex.self, to: UnsafeRawPointer.self)
    if let index = objc_getAssociatedObject(app, key) as? CollectionIndex { return index }
    let directory = macOriginDirectory()
    guard directory.own else { return nil }
    let index = CollectionIndex(directory.path)
    objc_setAssociatedObject(app, key, index, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return index
  }

  /// A change that arrives during an update is taken before it ends. After a failure, the next
  /// change or launch offers the same rows again.
  func update() async {
    guard !updating else { return }
    updating = true
    defer { updating = false }
    do {
      guard collectionRowsSearch else { return try await leave() }
      while try await take() {}
    } catch {
      NSLog("Exact could not update the collection's rows in Spotlight: %@", "\(error)")
    }
  }

  private func take() async throws -> Bool {
    var reset = false
    let (last, rows) = receiveRows { exact_rows_owed(directory, &reset, $0, $1) }
    guard last > 0 else { return false }
    if reset { try await index.deleteSearchableItems(withDomainIdentifiers: [Self.domain]) }
    let items = rows.compactMap { row in
      row.title.map { title in
        let attributes = CSSearchableItemAttributeSet(contentType: .item)
        attributes.title = title
        attributes.contentDescription = row.detail
        return CSSearchableItem(
          uniqueIdentifier: row.id, domainIdentifier: Self.domain, attributeSet: attributes)
      }
    }
    let gone = rows.filter { $0.title == nil }.map(\.id)
    if !items.isEmpty { try await index.indexSearchableItems(items) }
    if !gone.isEmpty { try await index.deleteSearchableItems(withIdentifiers: gone) }
    let taken = exact_rows_gave(directory, lost ? 0 : last)
    lost = false
    return taken
  }

  /// An earlier version of the app can have put the rows into Spotlight.
  private func leave() async throws {
    let given = directory + ".rows.given"
    guard FileManager.default.fileExists(atPath: given) else { return }
    try await index.deleteSearchableItems(withDomainIdentifiers: [Self.domain])
    try FileManager.default.removeItem(atPath: given)
  }

  private func reindex() async {
    if updating { lost = true } else { _ = exact_rows_gave(directory, 0) }
    await update()
  }

  nonisolated func searchableIndex(
    _ index: CSSearchableIndex,
    reindexAllSearchableItemsWithAcknowledgementHandler done: @escaping () -> Void
  ) {
    Task {
      await reindex()
      done()
    }
  }

  nonisolated func searchableIndex(
    _ index: CSSearchableIndex, reindexSearchableItemsWithIdentifiers identifiers: [String],
    acknowledgementHandler done: @escaping () -> Void
  ) {
    Task {
      await reindex()
      done()
    }
  }
}

extension ExactMacAppDelegate {
  @MainActor func openRow(_ id: String) { open(route: collectionRowRoute(id)) }
}
