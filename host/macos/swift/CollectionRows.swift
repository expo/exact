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
final class LiveRows: @unchecked Sendable {
  let raw: UnsafeRawPointer
  init(_ raw: UnsafeRawPointer) { self.raw = raw }
  deinit { exact_rows_drop(raw) }
}

@MainActor final class RowSource {
  let directory = macOriginDirectory()
  var live: LiveRows?
  var refused = false
  var waiting: [CheckedContinuation<LiveRows?, Never>] = []
  var index: CollectionIndex?
  private(set) var opening: Task<Void, Error>?
  private var queued = 0
  var starting = false
  var waitingForWindow = false

  init() {
    if directory.own && !collectionRowsSearch {
      let path = directory.path
      Task { await CollectionIndex.leave(path) }
    }
  }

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

  /// A later address must wait for the current lookup, even in a running app.
  func afterOpening(_ work: @escaping @MainActor () async throws -> Void) -> Task<Void, Error> {
    let previous = opening
    queued += 1
    let next = Task { @MainActor in
      defer {
        queued -= 1
        if queued == 0 { opening = nil }
      }
      _ = await previous?.result
      try await work()
    }
    opening = next
    return next
  }
}

/// A cold selection reserves the first window while the writer opens. Attach that
/// writer to the window only after its rows have supplied the first address.
@MainActor final class RowStartup: RowOrigin {
  private var answer: CheckedContinuation<UnsafeMutableRawPointer?, Never>?
  private var refusal: String?

  override func mount(_ raw: UnsafeMutableRawPointer, first: UInt64) {
    answer?.resume(returning: raw)
    answer = nil
  }

  override func refuse(_ message: String) {
    refusal = message
    answer?.resume(returning: nil)
    answer = nil
  }

  func open(_ app: ExactMacAppDelegate, _ id: String) async throws {
    let raw = await withCheckedContinuation {
      answer = $0
      begin(first: 1, size: ExactWindow.openingRect.size)
    }
    let address = raw == nil ? nil : await rowAddress(app, id)
    app.startIfNeeded(at: address ?? app.defaultStartURL, presentation: .restore) { _, view in
      view.originStartupStorage = self
      self.attachFirst(view)
    }
    guard let view = app.sessionView, let window = view.window as? ExactWindow else {
      if let raw { exact_session_free(raw) }
      throw RefusedRowAddress()
    }
    if let raw {
      super.mount(raw, first: 1)
    } else if let refusal {
      super.refuse(refusal)
    }
    showMacWindow(window)
    guard view.protocolOpens.booted else { throw RefusedRowAddress() }
    guard address != nil else { throw MissingCollectionRow() }
  }
}

/// The path that opens a row, or nil for a row that is gone or whose path the router refuses.
@MainActor private func rowAddress(_ app: ExactMacAppDelegate, _ id: String) async -> String? {
  guard let rows = await RowSource.of(app).ready() else { return nil }
  var address: String?
  exact_rows_address(rows.raw, id, id.utf8.count, &address) { address, bytes, count in
    address!.assumingMemoryBound(to: String?.self).pointee = String(
      decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
  }
  return address
}

/// A start that looks a row up owns the first window. The launch finishes after it.
@MainActor func waitsForRow(_ app: ExactMacAppDelegate) -> Bool {
  RowSource.of(app).starting
}

@discardableResult @MainActor func openMacProtocol(_ app: ExactMacAppDelegate, _ route: String)
  -> Bool
{
  let source = RowSource.of(app)
  guard source.opening != nil else { return receiveMacProtocol(app, route) }
  _ = source.afterOpening { _ = receiveMacProtocol(app, route) }
  return true
}

/// Wait until every window has its first frame and no open runs. The router then answers the
/// next open in the same call. Shortcuts itself gives an action 30 seconds.
@MainActor private func waitForWindows(_ source: RowSource) async throws {
  defer { source.waitingForWindow = false }
  let deadline = ContinuousClock.now + .seconds(10)
  while NSApp.windows.contains(where: {
    guard let view = ($0 as? ExactWindow)?.sessionView, !view.retired else { return false }
    return view.firstFrameTime == nil || !view.protocolOpens.idle
  }) {
    guard !source.refused, ContinuousClock.now < deadline else { throw RefusedRowAddress() }
    source.waitingForWindow = true
    try await Task.sleep(for: .milliseconds(50))
  }
}

@MainActor func openCollectionRow(_ app: ExactMacAppDelegate, _ id: String, spotlight: Bool)
  -> Task<Void, Error>
{
  let source = RowSource.of(app)
  if source.opening == nil && app.sessionView == nil
    && (app.windowRegistryStorage == nil || appLiveWindowCount(app) == 0)
  {
    source.live = nil
    source.refused = false
    source.starting = true
    let start = source.afterOpening {
      defer {
        source.starting = false
        app.finishWindowLaunch()
      }
      try await RowStartup().open(app, id)
    }
    app.startIfNeeded(presentation: .auxiliariesOnly)
    return start
  }
  return source.afterOpening {
    if !spotlight { try await waitForWindows(source) }
    let address = await rowAddress(app, id)
    guard address != nil || spotlight else { throw MissingCollectionRow() }
    guard receiveMacProtocol(app, address ?? app.defaultStartURL) else { throw RefusedRowAddress() }
  }
}

@MainActor func collectionRowsStarting(_ startup: MacOriginStartup) {
  guard let app = NSApp.delegate as? ExactMacAppDelegate else { return }
  _ = RowSource.of(app)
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
    guard source.directory.own, collectionRowsSearch else { return }
    let index = source.index ?? CollectionIndex(rows)
    source.index = index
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
    while pending {
      pending = false
      let requested = requests
      requests.removeAll()
      do {
        if try await take(live, force: !requested.isEmpty) {
          retry?.cancel()
          retry = nil
          delay = 1
          for done in requested { done() }
          continue
        }
      } catch {
        NSLog("Exact could not update the collection's rows in Spotlight: %@", "\(error)")
      }
      requests.append(contentsOf: requested)
    }
    // A forced batch includes a domain reset, even for an empty store. A missing batch
    // here means recording or sending it failed. No later write need wake us.
    if !requests.isEmpty && retry == nil {
      retry = Task { [weak self, delay] in
        do { try await Task.sleep(for: .seconds(delay)) } catch { return }
        await self?.retryRequests()
      }
      delay = min(delay * 2, 30)
    }
  }

  private func retryRequests() async {
    retry = nil
    if !requests.isEmpty { await update(live) }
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
