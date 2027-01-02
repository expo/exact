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

@MainActor func offersRows(_: ExactMacAppDelegate) -> Bool { true }

func readRows(until deadline: ContinuousClock.Instant) async throws -> [KeptRow] {
  let rows = try await RowSource.request(nil, until: deadline)
  while ContinuousClock.now < deadline {
    let (ready, result) = receiveRows { exact_rows_read(rows.raw, $0, $1) }
    if ready { return result }
    try await Task.sleep(until: min(deadline, .now + .milliseconds(50)), clock: .continuous)
  }
  throw RefusedRowAddress()
}

enum RowStep {
  case wait, start, lookup, missing, present, refuse

  enum Store { case closed, opening, ready, failed }

  static func next(
    expired: Bool = false, queued: Bool = false, retiring: Bool = false,
    store: Store = .closed, found: Bool? = nil, busy: Bool = false
  ) -> RowStep {
    if expired { return .refuse }
    if queued || retiring { return .wait }
    switch store {
    case .failed: return .refuse
    case .closed: return .start
    case .opening: return .wait
    case .ready:
      guard let found else { return .lookup }
      if !found { return .missing }
      return busy ? .wait : .present
    }
  }
}

/// A cold request owns the writer until it either releases it or hands it to the first window.
@MainActor private final class RowStartup: RowOrigin {
  var prepared: UnsafeMutableRawPointer?
  var failed = false

  override func mount(_ raw: UnsafeMutableRawPointer, first: UInt64) { prepared = raw }
  override func refuse(_ message: String) { failed = true }

  func present(_ app: ExactMacAppDelegate, _ route: String) throws {
    app.startIfNeeded(at: route, presentation: .restore) { _, view in
      view.originStartupStorage = self
      self.attachFirst(view)
    }
    guard let raw = prepared, let view = app.sessionView,
      view.originStartupStorage === self, let window = view.window as? ExactWindow
    else { throw RefusedRowAddress() }
    prepared = nil
    super.mount(raw, first: 1)
    guard view.protocolOpens.booted else {
      window.close()
      throw RefusedRowAddress()
    }
    showMacWindow(window)
  }
}

@MainActor final class RowSource {
  private enum Arrival: Equatable {
    case request(UUID)
    case link(String)
  }
  private var queue: [Arrival] = []
  fileprivate var live: LiveRows?
  fileprivate var index: CollectionIndex?

  static func of(_ app: ExactMacAppDelegate) -> RowSource {
    let key = unsafeBitCast(RowSource.self, to: UnsafeRawPointer.self)
    if let source = objc_getAssociatedObject(app, key) as? RowSource { return source }
    let source = RowSource()
    objc_setAssociatedObject(app, key, source, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return source
  }

  fileprivate func receive(_ app: ExactMacAppDelegate, _ route: String) {
    if queue.isEmpty {
      deliver(app, route)
    } else {
      queue.append(.link(route))
    }
  }

  private func deliver(_ app: ExactMacAppDelegate, _ route: String) {
    if app.sessionView == nil && (app.windowRegistryStorage == nil || appLiveWindowCount(app) == 0)
    {
      app.startIfNeeded(at: route, presentation: .restore)
      app.showPrimaryWindow()
    } else {
      _ = receiveMacProtocol(app, route)
    }
  }

  static func request(_ id: String?, until deadline: ContinuousClock.Instant) async throws
    -> LiveRows
  {
    guard let app = NSApp?.delegate as? ExactMacAppDelegate else { throw RefusedRowAddress() }
    return try await of(app).run(app, id, deadline)
  }

  private func run(_ app: ExactMacAppDelegate, _ id: String?, _ deadline: ContinuousClock.Instant)
    async throws -> LiveRows
  {
    let ticket = Arrival.request(UUID())
    queue.append(ticket)
    var cold: RowStartup?
    defer {
      if let raw = cold?.prepared { exact_session_free(raw) }
      cold = nil
      queue.removeAll { $0 == ticket }
      while case .link(let route) = queue.first {
        queue.removeFirst()
        deliver(app, route)
      }
    }
    while true {
      try Task.checkCancellation()
      let views = NSApp.windows.compactMap { ($0 as? ExactWindow)?.sessionView }.filter {
        !$0.retired
      }
      let store: RowStep.Store
      if let cold {
        store = cold.failed ? .failed : cold.prepared != nil && live != nil ? .ready : .opening
      } else if views.isEmpty {
        store = .closed
      } else {
        store = live != nil && views.contains { $0.session != nil } ? .ready : .opening
      }
      let queued = queue.first != ticket
      let retiring = !app.retiringSessions.isEmpty
      let busy = views.contains { $0.firstFrameTime == nil || !$0.protocolOpens.idle }
      func step(_ found: Bool? = nil) -> RowStep {
        .next(
          expired: .now >= deadline, queued: queued, retiring: retiring, store: store,
          found: found, busy: busy)
      }
      var next = step()
      if next == .lookup, let live {
        guard let id else { return live }
        let result = exact_rows_contains(live.raw, id, id.utf8.count)
        next = result < 0 ? .wait : step(result > 0)
      }
      switch next {
      case .refuse: throw RefusedRowAddress()
      case .missing: throw MissingCollectionRow()
      case .start:
        live = nil
        app.startIfNeeded(presentation: .auxiliariesOnly)
        cold = RowStartup()
        cold?.begin(first: 1, size: ExactWindow.openingRect.size)
        continue
      case .present:
        guard let live, let id, let route = rowRoute(id) else { throw RefusedRowAddress() }
        if let cold {
          try cold.present(app, route)
        } else if !receiveMacProtocol(app, route) {
          throw RefusedRowAddress()
        }
        return live
      case .wait, .lookup:
        try await Task.sleep(until: min(deadline, .now + .milliseconds(50)), clock: .continuous)
      }
    }
  }
}

@MainActor func openMacProtocol(_ app: ExactMacAppDelegate, _ route: String) {
  RowSource.of(app).receive(app, route)
}

func collectionRowsChanged(_ raw: UnsafeRawPointer?) {
  guard let raw else { return }
  let rows = LiveRows(raw)
  DispatchQueue.main.async {
    guard let app = NSApp.delegate as? ExactMacAppDelegate else { return }
    let source = RowSource.of(app)
    let first = source.live?.raw != rows.raw
    source.live = rows
    if let index = source.index {
      Task { await index.update(rows) }
      return
    }
    guard first else { return }
    let directory = macOriginDirectory()
    guard directory.own else { return }
    guard collectionRowsSearch else {
      Task { await CollectionIndex.leave(directory.path) }
      return
    }
    let index = CollectionIndex(rows)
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
