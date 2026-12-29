// Per-library TaskExecutor and background thread helper (LLP 1279.000 D5).
//
// All jobs enqueued on `LibraryExecutor` run synchronously on Exact's turn thread during
// `exact_turn`. A job enqueued from another thread (a finished `thread { ... }` or an
// author-started unstructured `Task`) wakes Exact through `host.wake` and runs in the next turn.

import CExactLibrary
import Darwin

internal func currentThreadID() -> UInt64 {
  var tid: UInt64 = 0
  pthread_threadid_np(nil, &tid)
  return tid
}

/// Cross-thread state belonging to one open library. Nothing is shared across openings (P12).
internal final class SharedState: @unchecked Sendable {
  let host: exact_host
  private var mutex = pthread_mutex_t()
  private var released = pthread_cond_t()
  private var queue: [UnownedJob] = []
  private var turning = false
  private var closing = false
  private var closed = false
  private var activeTid: UInt64 = 0
  /// How many live `Hold` references exist for each kept handle.
  private var held: [UInt64: Int] = [:]
  /// Handles whose last `Hold` was dropped, waiting for `EXACT_RELEASE`.
  private var free: [UInt64] = []

  init(host: exact_host) {
    self.host = host
    pthread_mutex_init(&mutex, nil)
    pthread_cond_init(&released, nil)
  }

  deinit {
    pthread_cond_destroy(&released)
    pthread_mutex_destroy(&mutex)
  }

  func wakeHost() {
    host.wake?(host.context, host.opening)
  }

  func enqueue(_ job: UnownedJob) {
    pthread_mutex_lock(&mutex)
    if closed {
      pthread_mutex_unlock(&mutex)
      return
    }
    queue.append(job)
    if closing {
      pthread_cond_broadcast(&released)
    }
    let shouldWake = !turning && !closing
    pthread_mutex_unlock(&mutex)
    if shouldWake {
      wakeHost()
    }
  }

  func prependJobs(_ jobs: ArraySlice<UnownedJob>) {
    guard !jobs.isEmpty else { return }
    pthread_mutex_lock(&mutex)
    if !closed {
      queue.insert(contentsOf: jobs, at: 0)
    }
    pthread_mutex_unlock(&mutex)
  }

  func beginTurn(tid: UInt64) {
    pthread_mutex_lock(&mutex)
    turning = true
    activeTid = tid
    pthread_mutex_unlock(&mutex)
  }

  func isOnTurnThread() -> Bool {
    let tid = currentThreadID()
    pthread_mutex_lock(&mutex)
    let matches = turning && activeTid == tid
    pthread_mutex_unlock(&mutex)
    return matches
  }

  func takeQueuedJobs() -> [UnownedJob] {
    pthread_mutex_lock(&mutex)
    if queue.isEmpty {
      pthread_mutex_unlock(&mutex)
      return []
    }
    let batch = queue
    queue.removeAll(keepingCapacity: true)
    pthread_mutex_unlock(&mutex)
    return batch
  }

  func drainFree(limit: Int) -> [UInt64] {
    guard limit > 0 else { return [] }
    pthread_mutex_lock(&mutex)
    if free.isEmpty {
      pthread_mutex_unlock(&mutex)
      return []
    }
    let count = min(free.count, limit)
    let taken = Array(free[0..<count])
    free.removeFirst(count)
    pthread_mutex_unlock(&mutex)
    return taken
  }

  /// Ends the turn and returns whether queued jobs or pending releases need another turn.
  func endTurn() -> Bool {
    pthread_mutex_lock(&mutex)
    turning = false
    activeTid = 0
    let hasWork = !queue.isEmpty || !free.isEmpty
    pthread_mutex_unlock(&mutex)
    return hasWork
  }

  func beginClosing() {
    pthread_mutex_lock(&mutex)
    closing = true
    turning = false
    activeTid = 0
    pthread_mutex_unlock(&mutex)
  }

  func markClosed() {
    pthread_mutex_lock(&mutex)
    closing = false
    closed = true
    queue.removeAll()
    pthread_mutex_unlock(&mutex)
  }

  func addHolds(handle: UInt64, count: Int) {
    guard count > 0 else { return }
    pthread_mutex_lock(&mutex)
    held[handle, default: 0] += count
    pthread_mutex_unlock(&mutex)
  }

  func releaseHold(handle: UInt64) {
    pthread_mutex_lock(&mutex)
    guard let current = held[handle] else {
      pthread_mutex_unlock(&mutex)
      return
    }
    let next = current - 1
    if next == 0 {
      held.removeValue(forKey: handle)
      free.append(handle)
      pthread_cond_broadcast(&released)
      let shouldWake = !turning && !closing && !closed
      pthread_mutex_unlock(&mutex)
      if shouldWake {
        wakeHost()
      }
    } else {
      held[handle] = next
      pthread_mutex_unlock(&mutex)
    }
  }

  func waitForAllHoldsReleased(drain: ([UnownedJob]) -> Void) {
    while true {
      pthread_mutex_lock(&mutex)
      while !held.isEmpty && queue.isEmpty {
        pthread_cond_wait(&released, &mutex)
      }
      if held.isEmpty {
        pthread_mutex_unlock(&mutex)
        return
      }
      let batch = queue
      queue.removeAll(keepingCapacity: true)
      pthread_mutex_unlock(&mutex)
      drain(batch)
      sched_yield()
    }
  }
}

/// Holds one reference to a table that Exact keeps. When the last `Hold` for a handle drops,
/// `SharedState` schedules one `EXACT_RELEASE`.
internal final class Hold: @unchecked Sendable {
  private let shared: SharedState
  private let handle: UInt64
  let data: UnsafePointer<UInt8>?
  let length: Int

  init(shared: SharedState, handle: UInt64, bytes: exact_bytes) {
    self.shared = shared
    self.handle = handle
    self.data = bytes.data
    self.length = bytes.length
  }

  deinit {
    shared.releaseHold(handle: handle)
  }
}

/// TaskExecutor owned by one open library. Jobs run strictly on Exact's turn thread.
@available(macOS 15.0, iOS 18.0, *)
internal final class LibraryExecutor: TaskExecutor, @unchecked Sendable {
  let shared: SharedState

  init(shared: SharedState) {
    self.shared = shared
  }

  func enqueue(_ job: consuming ExecutorJob) {
    shared.enqueue(UnownedJob(job))
  }

  func asUnownedTaskExecutor() -> UnownedTaskExecutor {
    UnownedTaskExecutor(ordinary: self)
  }

  /// Drains ready jobs for up to `maxWaves` waves, preserving any unexecuted suffix if
  /// `shouldStop()` becomes true so `close()` can still run and release those tasks.
  /// Returns the number of jobs executed.
  @discardableResult
  func drain(maxWaves: Int, shouldStop: () -> Bool) -> Int {
    let unowned = asUnownedTaskExecutor()
    var ran = 0
    for _ in 0..<maxWaves {
      if shouldStop() { return ran }
      let batch = shared.takeQueuedJobs()
      if batch.isEmpty { return ran }
      for index in batch.indices {
        if shouldStop() {
          shared.prependJobs(batch[index...])
          return ran
        }
        ran += 1
        batch[index].runSynchronously(on: unowned)
      }
    }
    return ran
  }
}

/// Bridges an asynchronous result or cancellation onto a `CheckedContinuation`, ensuring the
/// continuation is resumed at most once even if cancellation races with completion across threads.
internal final class Waiter<T: Sendable>: @unchecked Sendable {
  private var mutex = pthread_mutex_t()
  private var continuation: CheckedContinuation<T, any Error>?
  private var resolved: Result<T, any Error>?

  init() {
    pthread_mutex_init(&mutex, nil)
  }

  deinit {
    pthread_mutex_destroy(&mutex)
  }

  func wait() async throws -> T {
    try await withTaskCancellationHandler {
      try await withCheckedThrowingContinuation { continuation in
        pthread_mutex_lock(&mutex)
        if let resolved {
          pthread_mutex_unlock(&mutex)
          continuation.resume(with: resolved)
        } else {
          self.continuation = continuation
          pthread_mutex_unlock(&mutex)
        }
      }
    } onCancel: {
      self.resolve(.failure(CancellationError()))
    }
  }

  @discardableResult
  func resolve(_ result: Result<T, any Error>) -> Bool {
    pthread_mutex_lock(&mutex)
    if resolved != nil {
      pthread_mutex_unlock(&mutex)
      return false
    }
    resolved = result
    let continuation = self.continuation
    self.continuation = nil
    pthread_mutex_unlock(&mutex)
    continuation?.resume(with: result)
    return true
  }
}

/// Tracks one POSIX thread started by `ExactApp.thread` so the library joins it before closing.
internal final class TrackedThread: @unchecked Sendable {
  private var mutex = pthread_mutex_t()
  private var finished = false
  private var runBody: (@Sendable () -> (@Sendable () -> Void))?
  var handle: pthread_t?

  init(_ body: @escaping @Sendable () -> (@Sendable () -> Void)) {
    self.runBody = body
    pthread_mutex_init(&mutex, nil)
  }

  deinit {
    pthread_mutex_destroy(&mutex)
  }

  private func takeAndRun() -> (@Sendable () -> Void)? {
    let body = runBody
    runBody = nil
    return body?()
  }

  func execute() {
    // Destroy `runBody` and everything `work` captured (such as `Kept`) and mark `finished`
    // before resolving the waiter so the woken turn reaps the thread and releases the hold at once.
    let notify = takeAndRun()
    pthread_mutex_lock(&mutex)
    finished = true
    pthread_mutex_unlock(&mutex)
    notify?()
  }

  var isFinished: Bool {
    pthread_mutex_lock(&mutex)
    let value = finished
    pthread_mutex_unlock(&mutex)
    return value
  }
}

private let threadEntry: @convention(c) (UnsafeMutableRawPointer) -> UnsafeMutableRawPointer? = {
  raw in
  let tracked = Unmanaged<TrackedThread>.fromOpaque(raw).takeRetainedValue()
  tracked.execute()
  return nil
}

/// Runs `work` on a new OS thread and returns its result on the library's turn thread.
/// The library waits for all threads started through this function before `close` returns.
public func thread<T: Sendable>(
  _ work: @escaping @Sendable () throws -> T
) async throws -> T {
  guard #available(macOS 15.0, iOS 18.0, *), let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  let waiter = Waiter<T>()
  let tracked = TrackedThread {
    let outcome: Result<T, any Error>
    do {
      outcome = .success(try work())
    } catch let error as ExactError {
      outcome = .failure(error)
    } catch {
      outcome = .failure(ExactError.code("E_PANIC", String(describing: error)))
    }
    return { waiter.resolve(outcome) }
  }
  var handle: pthread_t?
  let raw = Unmanaged.passRetained(tracked).toOpaque()
  let status = pthread_create(&handle, nil, threadEntry, raw)
  if status != 0 {
    Unmanaged<TrackedThread>.fromOpaque(raw).release()
    throw ExactError.code("E_THREAD", "pthread_create failed with code \(status)")
  }
  tracked.handle = handle
  runtime.registerThread(tracked)
  return try await waiter.wait()
}
