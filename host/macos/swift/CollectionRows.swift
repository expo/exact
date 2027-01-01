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

/// The writer transfers one reference. Its mutex protects the map during a read.
private final class LiveRows: @unchecked Sendable {
  let raw: UnsafeRawPointer
  init(_ raw: UnsafeRawPointer) { self.raw = raw }
  deinit { exact_rows_drop(raw) }
}

@MainActor private final class RowSource {
  let directory = macOriginDirectory()
  var live: LiveRows?
  var refused = false
  var waiting: [CheckedContinuation<LiveRows?, Never>] = []
  var index: CollectionIndex?

  static func of(_ app: ExactMacAppDelegate) -> RowSource {
    let key = unsafeBitCast(RowSource.self, to: UnsafeRawPointer.self)
    if let source = objc_getAssociatedObject(app, key) as? RowSource { return source }
    let source = RowSource()
    objc_setAssociatedObject(app, key, source, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return source
  }

  func set(_ rows: LiveRows?) {
    live = rows
    refused = rows == nil
    for request in waiting { request.resume(returning: rows) }
    waiting.removeAll()
  }

  func ready() async -> LiveRows? {
    if live != nil || refused { return live }
    return await withCheckedContinuation { waiting.append($0) }
  }
}

@MainActor func collectionRowsRefused(_ startup: MacOriginStartup) {
  guard let app = NSApp.delegate as? ExactMacAppDelegate else { return }
  RowSource.of(app).set(nil)
}

func keptCollectionRows() async -> [KeptRow] {
  guard let app = await NSApp.delegate as? ExactMacAppDelegate,
    let rows = await RowSource.of(app).ready()
  else { return [] }
  return receiveRows { exact_rows_read(rows.raw, $0, $1) }.1
}

/// The first call makes the store available even when only Shortcuts reads it.
func collectionRowsChanged(_ raw: UnsafeRawPointer?) {
  let rows = LiveRows(raw!)
  DispatchQueue.main.async {
    guard let app = NSApp.delegate as? ExactMacAppDelegate else { return }
    let source = RowSource.of(app)
    source.set(rows)
    let directory = source.directory
    guard directory.own else { return }
    if collectionRowsSearch {
      let index = source.index ?? CollectionIndex(rows)
      source.index = index
      Task { await index.update(rows) }
    } else {
      Task { await CollectionIndex.leave(directory.path) }
    }
  }
}

actor CollectionIndex: NSObject, CSSearchableIndexDelegate {
  private static let domain = "exact.rows"
  private let index = CSSearchableIndex.default()
  private var live: LiveRows
  private var updating = false
  private var pending = false
  private var requests: [() -> Void] = []

  fileprivate init(_ rows: LiveRows) {
    live = rows
    super.init()
    index.indexDelegate = self
  }

  func reindex(_ done: @escaping () -> Void) async {
    requests.append(done)
    await update(live)
  }

  /// A request received during a suspended send needs its own pass, even if that send fails.
  fileprivate func update(_ rows: LiveRows) async {
    live = rows
    pending = true
    guard !updating else { return }
    updating = true
    defer { updating = false }
    while pending {
      pending = false
      let requested = requests
      requests.removeAll()
      do {
        if try await take(live, force: !requested.isEmpty) {
          for done in requested { done() }
          continue
        }
      } catch {
        NSLog("Exact could not update the collection's rows in Spotlight: %@", "\(error)")
      }
      requests.append(contentsOf: requested)
    }
  }

  private func take(_ rows: LiveRows, force: Bool) async throws -> Bool {
    var reset = false
    let (batch, changes) = receiveRows { exact_rows_owed(rows.raw, force, &reset, $0, $1) }
    guard let batch else { return false }
    var sent = false
    defer { if !sent { _ = exact_rows_finish(batch, false) } }
    if reset { try await index.deleteSearchableItems(withDomainIdentifiers: [Self.domain]) }
    let items = changes.compactMap { row in
      row.title.map { title in
        let attributes = CSSearchableItemAttributeSet(contentType: .item)
        attributes.title = title
        attributes.contentDescription = row.detail
        return CSSearchableItem(
          uniqueIdentifier: row.id, domainIdentifier: Self.domain, attributeSet: attributes)
      }
    }
    let gone = changes.filter { $0.title == nil }.map(\.id)
    if !items.isEmpty { try await index.indexSearchableItems(items) }
    if !gone.isEmpty { try await index.deleteSearchableItems(withIdentifiers: gone) }
    sent = true
    return exact_rows_finish(batch, true)
  }

  /// An earlier version can have submitted a batch without seeing the acknowledgement.
  static func leave(_ directory: String) async {
    let given = directory + ".rows.given"
    guard FileManager.default.fileExists(atPath: given) else { return }
    do {
      // A stop after deletion must force a fresh publication if search returns.
      try Data().write(to: URL(fileURLWithPath: given), options: .atomic)
      try await CSSearchableIndex.default().deleteSearchableItems(withDomainIdentifiers: [domain])
      try FileManager.default.removeItem(atPath: given)
    } catch {
      NSLog("Exact could not remove the collection's rows from Spotlight: %@", "\(error)")
    }
  }

  nonisolated func searchableIndex(
    _ index: CSSearchableIndex,
    reindexAllSearchableItemsWithAcknowledgementHandler done: @escaping () -> Void
  ) {
    Task { await reindex(done) }
  }

  nonisolated func searchableIndex(
    _ index: CSSearchableIndex, reindexSearchableItemsWithIdentifiers identifiers: [String],
    acknowledgementHandler done: @escaping () -> Void
  ) {
    Task { await reindex(done) }
  }
}
