import AppKit
import CoreSpotlight

/// A row that the collection's writer keeps for Spotlight. A deleted row has no title.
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
final class LiveRows: @unchecked Sendable {
  let raw: UnsafeRawPointer
  init(_ raw: UnsafeRawPointer) { self.raw = raw }
  deinit { exact_rows_drop(raw) }
}

/// The first call comes when the store opens, the later ones after a write that changes a label.
/// With `search` off, the only call comes without rows.
func collectionRowsChanged(_ raw: UnsafeRawPointer?) {
  let rows = raw.map(LiveRows.init)
  DispatchQueue.main.async {
    guard let app = NSApp.delegate as? ExactMacAppDelegate else { return }
    let key = unsafeBitCast(CollectionIndex.self, to: UnsafeRawPointer.self)
    if let rows, let index = objc_getAssociatedObject(app, key) as? CollectionIndex {
      Task { await index.update(rows) }
      return
    }
    let directory = macOriginDirectory()
    guard directory.own else { return }
    guard let rows else {
      Task { await CollectionIndex.leave(directory.path) }
      return
    }
    let index = CollectionIndex(rows)
    objc_setAssociatedObject(app, key, index, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    Task { await index.update(rows) }
  }
}

actor CollectionIndex: NSObject, CSSearchableIndexDelegate {
  private static let domain = "exact.rows"
  private let index = CSSearchableIndex.default()
  private var live: LiveRows
  private var updating = false
  private var pending = false
  private var requests: [() -> Void] = []
  private var retry: Task<Void, Never>?
  private var delay = 1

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
    var failed = false
    while pending {
      pending = false
      let requested = requests
      requests.removeAll()
      do {
        if try await take(live, force: !requested.isEmpty) {
          retry?.cancel()
          retry = nil
          delay = 1
          failed = false
          for done in requested { done() }
          continue
        }
      } catch {
        NSLog("Exact could not update the collection's rows in Spotlight: %@", "\(error)")
      }
      failed = true
      requests.append(contentsOf: requested)
    }
    // No later write need wake us.
    if failed && retry == nil {
      retry = Task { [weak self, delay] in
        do { try await Task.sleep(for: .seconds(delay)) } catch { return }
        await self?.tryAgain()
      }
      delay = min(delay * 2, 30)
    }
  }

  private func tryAgain() async {
    retry = nil
    await update(live)
  }

  /// False if the rows could not be recorded or Spotlight's acceptance could not.
  private func take(_ rows: LiveRows, force: Bool) async throws -> Bool {
    var reset = false
    let (batch, changes) = receiveRows { exact_rows_owed(rows.raw, force, &reset, $0, $1) }
    guard let batch else { return !reset }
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
    let given = URL(fileURLWithPath: directory + ".rows.given")
    let cleared = Data("cleared".utf8)
    if (try? Data(contentsOf: given, options: .mappedIfSafe)) == cleared { return }
    // If the app stops after deletion, the next launch must republish every row.
    guard unlink(given.path) == 0 || errno == ENOENT else {
      NSLog("Exact could not remove the Spotlight record: %s", strerror(errno))
      return
    }
    do {
      try await CSSearchableIndex.default().deleteSearchableItems(withDomainIdentifiers: [domain])
    } catch {
      NSLog("Exact could not remove the collection's rows from Spotlight: %@", "\(error)")
      return
    }
    do {
      try cleared.write(to: given, options: .atomic)
    } catch {
      NSLog("Exact could not record the removal of the collection's rows: %@", "\(error)")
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
