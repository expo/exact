// Contract streams (`Stream<T>` latest-value and `EveryStream<T>` every-value/backpressured)
// pushed from any thread, with zero-copy `Table<Row>` and `Bytes` handles (LLP 1279 step 5c).

import CExactLibrary

#if canImport(Darwin)
  import Darwin
#elseif canImport(Glibc)
  import Glibc
#elseif canImport(Android)
  import Android
#elseif canImport(Musl)
  import Musl
#endif

/// Default bounded capacity for `EveryStream` (`every-value` / lossless) streams.
public let defaultEveryStreamCapacity: UInt32 = 64

/// Immutable shared byte buffer that crosses into Exact as a zero-copy `exact_view` handle.
public struct Bytes: Equatable, Sendable {
  internal let box: SlabBox

  public init(_ bytes: [UInt8]) {
    self.box = SlabBox(copying: bytes)
  }

  public init(_ text: String) {
    self.box = SlabBox(copying: Array(text.utf8))
  }

  public var count: Int { box.length }
  public var isEmpty: Bool { box.length == 0 }

  public func withUnsafeBytes<T>(_ body: (UnsafeRawBufferPointer) throws -> T) rethrows -> T {
    try withExtendedLifetime(box) {
      try body(box.rawBuffer)
    }
  }

  public var bytes: [UInt8] {
    withUnsafeBytes { Array($0) }
  }

  public static func == (lhs: Bytes, rhs: Bytes) -> Bool {
    guard lhs.count == rhs.count else { return false }
    if lhs.box === rhs.box { return true }
    return lhs.withUnsafeBytes { a in
      rhs.withUnsafeBytes { b in
        guard let pa = a.baseAddress, let pb = b.baseAddress else { return a.isEmpty && b.isEmpty }
        return memcmp(pa, pb, a.count) == 0
      }
    }
  }
}

/// Wire representation of one sample pushed through a `Stream` or `EveryStream`.
public enum StreamSampleWire: @unchecked Sendable {
  case value(Value)
  case ownedView(SlabBox, isBytes: Bool)
  case exactHandle(ExactHoldBox, isBytes: Bool)
}

/// Values that can be pushed through a `Stream<T>` or `EveryStream<T>`.
public protocol ExactStreamPayload: Sendable {
  func intoStreamWire() -> StreamSampleWire
}

extension ExactContractValue {
  public func intoStreamWire() -> StreamSampleWire {
    .value(toExactValue())
  }
}

extension Bytes: ExactStreamPayload {
  public func intoStreamWire() -> StreamSampleWire {
    .ownedView(box, isBytes: true)
  }
}

/// Result of a non-blocking `trySend` on a stream.
public enum StreamTrySendResult: Equatable, Sendable {
  case sent
  case full
  case closed
}

internal protocol AnyStreamSource: AnyObject, Sendable {
  func drain(emit: (StreamSampleWire) -> Void) -> Bool
  func grantDemand(_ credits: UInt32)
  func closeFromHost()
}

internal final class LatestChannel<Element: ExactStreamPayload>: AnyStreamSource,
  @unchecked Sendable
{
  private let call: UInt64
  private let shared: SharedState
  private var mutex = pthread_mutex_t()
  private var pending: Element?
  private var notified = false
  private var closedByHost = false
  private var closedBySender = false

  init(call: UInt64, shared: SharedState) {
    self.call = call
    self.shared = shared
    pthread_mutex_init(&mutex, nil)
  }

  deinit {
    pthread_mutex_destroy(&mutex)
  }

  var isClosed: Bool {
    pthread_mutex_lock(&mutex)
    let value = closedByHost || closedBySender
    pthread_mutex_unlock(&mutex)
    return value
  }

  func trySend(_ value: Element) -> StreamTrySendResult {
    pthread_mutex_lock(&mutex)
    if closedByHost || closedBySender {
      pthread_mutex_unlock(&mutex)
      return .closed
    }
    pending = value
    let shouldWake = !notified
    notified = true
    pthread_mutex_unlock(&mutex)
    if shouldWake {
      shared.wakeStream(call)
    }
    return .sent
  }

  func closeFromSender() {
    pthread_mutex_lock(&mutex)
    if closedByHost || closedBySender {
      pthread_mutex_unlock(&mutex)
      return
    }
    closedBySender = true
    let shouldWake = !notified
    notified = true
    pthread_mutex_unlock(&mutex)
    if shouldWake {
      shared.wakeStream(call)
    }
  }

  func drain(emit: (StreamSampleWire) -> Void) -> Bool {
    pthread_mutex_lock(&mutex)
    notified = false
    if closedByHost {
      pending = nil
      pthread_mutex_unlock(&mutex)
      return false
    }
    let item = pending
    pending = nil
    let ended = closedBySender
    pthread_mutex_unlock(&mutex)
    if let item {
      emit(item.intoStreamWire())
    }
    return ended
  }

  func grantDemand(_ credits: UInt32) {}

  func closeFromHost() {
    pthread_mutex_lock(&mutex)
    closedByHost = true
    pending = nil
    pthread_mutex_unlock(&mutex)
  }
}

internal final class EveryChannel<Element: ExactStreamPayload>: AnyStreamSource,
  @unchecked Sendable
{
  private let call: UInt64
  private let shared: SharedState
  private var mutex = pthread_mutex_t()
  private var spaceCond = pthread_cond_t()
  private var queue: [Element] = []
  private let recentCapacity: Int?
  private var credits: Int
  private var notified = false
  private var closedByHost = false
  private var closedBySender = false
  private var nextWaiterId: UInt64 = 0
  private var waiters: [UInt64: Waiter<Void>] = [:]

  init(call: UInt64, capacity: UInt32, shared: SharedState, recent: Bool) {
    self.recentCapacity = recent ? Int(max(1, capacity)) : nil
    self.call = call
    self.credits = Int(max(1, capacity))
    self.shared = shared
    pthread_mutex_init(&mutex, nil)
    pthread_cond_init(&spaceCond, nil)
  }

  deinit {
    pthread_cond_destroy(&spaceCond)
    pthread_mutex_destroy(&mutex)
  }

  var isClosed: Bool {
    pthread_mutex_lock(&mutex)
    let value = closedByHost || closedBySender
    pthread_mutex_unlock(&mutex)
    return value
  }

  func trySend(_ value: Element) -> StreamTrySendResult {
    pthread_mutex_lock(&mutex)
    if closedByHost || closedBySender {
      pthread_mutex_unlock(&mutex)
      return .closed
    }
    if let capacity = recentCapacity {
      // A replaceable sample spends its credit only when the screen takes it.
      if queue.count == capacity {
        queue.removeFirst()
      }
    } else {
      if credits == 0 {
        pthread_mutex_unlock(&mutex)
        return .full
      }
      credits -= 1
    }
    queue.append(value)
    let shouldWake = !notified && (recentCapacity == nil || credits > 0)
    if shouldWake { notified = true }
    pthread_mutex_unlock(&mutex)
    if shouldWake {
      shared.wakeStream(call)
    }
    return .sent
  }

  private enum SendStep {
    case sent(shouldWake: Bool)
    case wait(UInt64, Waiter<Void>)
    case closed
  }

  private func attemptSendOrWait(_ value: Element) -> SendStep {
    pthread_mutex_lock(&mutex)
    if closedByHost || closedBySender {
      pthread_mutex_unlock(&mutex)
      return .closed
    }
    if credits > 0 {
      credits -= 1
      queue.append(value)
      let shouldWake = !notified
      notified = true
      pthread_mutex_unlock(&mutex)
      return .sent(shouldWake: shouldWake)
    }
    nextWaiterId &+= 1
    if nextWaiterId == 0 { nextWaiterId = 1 }
    let wid = nextWaiterId
    let waiter = Waiter<Void>()
    waiters[wid] = waiter
    pthread_mutex_unlock(&mutex)
    return .wait(wid, waiter)
  }

  private func sendRecent(_ value: Element) throws {
    if trySend(value) == .closed {
      throw ExactError.code("E_CLOSED", "the stream closed")
    }
  }

  func send(_ value: Element) async throws {
    if recentCapacity != nil { return try sendRecent(value) }
    while true {
      switch attemptSendOrWait(value) {
      case .closed:
        throw ExactError.code("E_CLOSED", "the stream closed")
      case .sent(let shouldWake):
        if shouldWake {
          shared.wakeStream(call)
        }
        return
      case .wait(let wid, let waiter):
        do {
          try await waiter.wait {
            self.removeWaiter(wid)
          }
        } catch {
          self.removeWaiter(wid)
          throw error
        }
      }
    }
  }

  private func removeWaiter(_ wid: UInt64) {
    pthread_mutex_lock(&mutex)
    waiters.removeValue(forKey: wid)
    pthread_mutex_unlock(&mutex)
  }

  func sendBlocking(_ value: Element) throws {
    if recentCapacity != nil { return try sendRecent(value) }
    if shared.isOnTurnThread() {
      throw ExactError.code(
        "E_WOULD_DEADLOCK",
        "sendBlocking cannot run on the library turn thread; use `try await send(_:)` instead"
      )
    }
    pthread_mutex_lock(&mutex)
    while !closedByHost && !closedBySender && credits == 0 {
      pthread_cond_wait(&spaceCond, &mutex)
    }
    if closedByHost || closedBySender {
      pthread_mutex_unlock(&mutex)
      throw ExactError.code("E_CLOSED", "the stream closed")
    }
    credits -= 1
    queue.append(value)
    let shouldWake = !notified
    notified = true
    pthread_mutex_unlock(&mutex)
    if shouldWake {
      shared.wakeStream(call)
    }
  }

  func closeFromSender() {
    pthread_mutex_lock(&mutex)
    if closedByHost || closedBySender {
      pthread_mutex_unlock(&mutex)
      return
    }
    closedBySender = true
    let shouldWake = !notified
    notified = true
    let pendingWaiters = Array(waiters.values)
    waiters.removeAll()
    pthread_cond_broadcast(&spaceCond)
    pthread_mutex_unlock(&mutex)
    let err = ExactError.code("E_CLOSED", "the stream closed")
    for w in pendingWaiters { w.resolve(.failure(err)) }
    if shouldWake {
      shared.wakeStream(call)
    }
  }

  func drain(emit: (StreamSampleWire) -> Void) -> Bool {
    pthread_mutex_lock(&mutex)
    notified = false
    if closedByHost {
      queue.removeAll()
      pthread_mutex_unlock(&mutex)
      return false
    }
    let count = recentCapacity == nil ? queue.count : min(queue.count, credits)
    let items = queue.prefix(count)
    queue.removeFirst(count)
    if recentCapacity != nil { credits -= count }
    let ended = closedBySender && queue.isEmpty
    pthread_mutex_unlock(&mutex)
    for item in items {
      emit(item.intoStreamWire())
    }
    return ended
  }

  func grantDemand(_ delta: UInt32) {
    pthread_mutex_lock(&mutex)
    if closedByHost || (closedBySender && queue.isEmpty) {
      pthread_mutex_unlock(&mutex)
      return
    }
    credits += Int(delta)
    if recentCapacity != nil {
      let wake = !notified && !queue.isEmpty && credits > 0
      if wake { notified = true }
      pthread_mutex_unlock(&mutex)
      if wake { shared.wakeStream(call) }
      return
    }
    let pendingWaiters = Array(waiters.values)
    waiters.removeAll()
    pthread_cond_broadcast(&spaceCond)
    pthread_mutex_unlock(&mutex)
    for w in pendingWaiters { w.resolve(.success(())) }
  }

  func closeFromHost() {
    pthread_mutex_lock(&mutex)
    closedByHost = true
    queue.removeAll()
    let pendingWaiters = Array(waiters.values)
    waiters.removeAll()
    pthread_cond_broadcast(&spaceCond)
    pthread_mutex_unlock(&mutex)
    let err = ExactError.code("E_CLOSED", "the stream closed")
    for w in pendingWaiters { w.resolve(.failure(err)) }
  }
}

/// Sender handle for a `latest-value` Contract stream: overwrites undelivered samples in place
/// without blocking producers and commits at most once per display frame.
///
/// Thread-safe (`Sendable`): push from the library's turn thread or any background OS thread.
/// When the last reference drops, the stream closes cleanly (`EXACT_STREAM_END`).
public final class Stream<Element: ExactStreamPayload>: @unchecked Sendable {
  private let channel: LatestChannel<Element>

  internal init(channel: LatestChannel<Element>) {
    self.channel = channel
  }

  deinit {
    channel.closeFromSender()
  }

  /// Opens a latest-value stream for the active source call (used by generated `ExactEntry.swift`).
  public static func _openForCurrentCall() throws -> Stream<Element> {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    let call = runtime.openStreamHeader(kind: UInt8(EXACT_STREAM_LATEST), capacity: 1)
    let ch = LatestChannel<Element>(call: call, shared: runtime.shared)
    runtime.streams[call] = ch
    return Stream(channel: ch)
  }

  /// True once the screen unmounted or the stream closed.
  public var isClosed: Bool { channel.isClosed }

  /// Closes the stream cleanly from the sender side (draining any pending value first).
  public func close() {
    channel.closeFromSender()
  }

  /// Pushes `value` immediately from any thread without blocking. Replaces any undelivered sample.
  public func push(_ value: Element) throws {
    if channel.trySend(value) == .closed {
      throw ExactError.code("E_CLOSED", "the stream closed")
    }
  }

  /// Attempts to send `value` without waiting.
  @discardableResult
  public func trySend(_ value: Element) -> StreamTrySendResult {
    channel.trySend(value)
  }

  /// Sends `value` asynchronously (resolves immediately for latest-value streams).
  public func send(_ value: Element) async throws {
    try push(value)
  }

  /// Sends `value` synchronously from any thread (never blocks for latest-value streams).
  public func sendBlocking(_ value: Element) throws {
    try push(value)
  }
}

/// Sender handle for an `every-value` (lossless, backpressured) Contract stream: delivers every
/// sample in order and holds producers back when the consumer credit window is full.
///
/// Thread-safe (`Sendable`): call `try await send(_:)` from async code or `sendBlocking(_:)` from
/// any background OS thread. When the last reference drops, the stream closes cleanly.
public final class EveryStream<Element: ExactStreamPayload>: @unchecked Sendable {
  private let channel: EveryChannel<Element>

  internal init(channel: EveryChannel<Element>) {
    self.channel = channel
  }

  deinit {
    channel.closeFromSender()
  }

  /// Opens an every-value stream for the active source call (used by generated `ExactEntry.swift`).
  public static func _openForCurrentCall(
    capacity: UInt32 = defaultEveryStreamCapacity, recent: Bool = false
  ) throws
    -> EveryStream<Element>
  {
    guard let runtime = currentRuntimeOnTurnThread() else {
      throw ExactError.code(
        "E_CONTEXT", "only the code of a source can do this, on the library's thread")
    }
    let cap = max(1, capacity)
    let call = runtime.openStreamHeader(kind: UInt8(EXACT_STREAM_EVERY), capacity: cap)
    let ch = EveryChannel<Element>(
      call: call, capacity: cap, shared: runtime.shared, recent: recent)
    runtime.streams[call] = ch
    return EveryStream(channel: ch)
  }

  /// True once the screen unmounted or the stream closed.
  public var isClosed: Bool { channel.isClosed }

  /// Closes the stream cleanly from the sender side (draining any queued values first).
  public func close() {
    channel.closeFromSender()
  }

  /// Attempts to enqueue `value` without waiting, returning `.full` if credits are exhausted.
  @discardableResult
  public func trySend(_ value: Element) -> StreamTrySendResult {
    channel.trySend(value)
  }

  /// Sends `value` asynchronously, suspending while the consumer credit window is full.
  public func send(_ value: Element) async throws {
    try await channel.send(value)
  }

  /// Sends `value` synchronously from any background OS thread, blocking until consumer credits
  /// arrive or the stream closes. Refuses with `E_WOULD_DEADLOCK` if called on the turn thread.
  public func sendBlocking(_ value: Element) throws {
    try channel.sendBlocking(value)
  }
}

extension Runtime {
  internal func openStreamHeader(kind: UInt8, capacity: UInt32) -> UInt64 {
    let call = CurrentContext.callID
    work.pushBack(
      WorkItem(
        call: call,
        request: nil,
        payload: .record([
          .number(Double(EXACT_STREAM_OPEN)),
          .number(Double(call)),
          .number(Double(kind)),
          .number(Double(capacity)),
        ]),
        body: nil,
        viewIndex: nil
      )
    )
    return call
  }

  internal func drainStreamsAndRefreshes() {
    let (readyStreams, refreshAll, refreshNames) = shared.takeReadyStreamsAndRefreshes()
    if !readyStreams.isEmpty {
      var endedCalls: [UInt64] = []
      for call in readyStreams {
        guard let source = streams[call] else { continue }
        let ended = source.drain { wire in
          let payload: WorkItem.Payload
          switch wire {
          case .value(let val):
            payload = .record([
              .number(Double(EXACT_STREAM_EMIT)),
              .number(Double(call)),
              val,
            ])
          case .ownedView(let box, let isBytes):
            payload = .streamEmitView(box, isBytes: isBytes)
          case .exactHandle(let hold, let isBytes):
            payload = .streamEmitHandle(hold.handle, hold, isBytes: isBytes)
          }
          work.pushBack(
            WorkItem(
              call: call,
              request: nil,
              payload: payload,
              body: nil,
              viewIndex: nil
            )
          )
        }
        if ended {
          work.pushBack(
            WorkItem(
              call: call,
              request: nil,
              payload: .record([
                .number(Double(EXACT_STREAM_END)),
                .number(Double(call)),
              ]),
              body: nil,
              viewIndex: nil
            )
          )
          endedCalls.append(call)
        }
      }
      for call in endedCalls {
        streams.removeValue(forKey: call)
      }
    }
    if refreshAll || !refreshNames.isEmpty {
      let names: [Value] = refreshAll ? [] : refreshNames.map { .text($0) }
      work.pushFront(
        WorkItem(
          call: UInt64(EXACT_SESSION),
          request: nil,
          payload: .record([
            .number(Double(EXACT_REFRESH)),
            .list(names),
          ]),
          body: nil,
          viewIndex: nil
        )
      )
    }
  }
}
