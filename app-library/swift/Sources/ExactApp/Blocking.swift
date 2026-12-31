// Per-opening blocking worker pool so native file I/O and CPU work never stall the library's
// turn thread (LLP 1279 step 5, P12).
//
// No process-wide global pool: workers belong to the open library, reuse warm idle threads with a
// 10 s idle timeout, spawn without an artificial concurrency cap, and join when the opening closes.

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

private let idleTimeoutSecs: Int = 10

private final class BlockingWorkerArg: @unchecked Sendable {
  let pool: BlockingPool
  var firstJob: (@Sendable () -> Void)?

  init(pool: BlockingPool, firstJob: @escaping @Sendable () -> Void) {
    self.pool = pool
    self.firstJob = firstJob
  }
}

#if canImport(Darwin)
  private let blockingWorkerEntry:
    @convention(c) (UnsafeMutableRawPointer) -> UnsafeMutableRawPointer? = { raw in
      let arg = Unmanaged<BlockingWorkerArg>.fromOpaque(raw).takeRetainedValue()
      let first = arg.firstJob
      arg.firstJob = nil
      arg.pool.workerLoop(firstJob: first)
      return nil
    }
#else
  private let blockingWorkerEntry:
    @convention(c) (UnsafeMutableRawPointer?) -> UnsafeMutableRawPointer? = { raw in
      guard let raw else { return nil }
      let arg = Unmanaged<BlockingWorkerArg>.fromOpaque(raw).takeRetainedValue()
      let first = arg.firstJob
      arg.firstJob = nil
      arg.pool.workerLoop(firstJob: first)
      return nil
    }
#endif

/// Per-opening warm worker pool (zero process-wide state, P12; unbounded concurrency).
internal final class BlockingPool: @unchecked Sendable {
  private var mutex = pthread_mutex_t()
  private var cond = pthread_cond_t()
  private var jobs: [@Sendable () -> Void] = []
  private var jobHead = 0
  private var idle = 0
  private var closed = false
  private var activeWorkers = 0
  #if canImport(Darwin)
    private var threads: [pthread_t] = []
  #else
    private var threads: [pthread_t] = []
  #endif
  private var finishedThreads: [pthread_t] = []

  init() {
    pthread_mutex_init(&mutex, nil)
    pthread_cond_init(&cond, nil)
  }

  deinit {
    pthread_cond_destroy(&cond)
    pthread_mutex_destroy(&mutex)
  }

  private func popJobLocked() -> (@Sendable () -> Void)? {
    guard jobHead < jobs.count else { return nil }
    let job = jobs[jobHead]
    jobHead += 1
    if jobHead == jobs.count {
      jobs.removeAll(keepingCapacity: true)
      jobHead = 0
    } else if jobHead > 32 && jobHead * 2 >= jobs.count {
      jobs.removeFirst(jobHead)
      jobHead = 0
    }
    return job
  }

  private func pendingJobCountLocked() -> Int {
    jobs.count - jobHead
  }

  func submit(_ job: @escaping @Sendable () -> Void) throws {
    var toJoin: [pthread_t] = []
    pthread_mutex_lock(&mutex)
    if !finishedThreads.isEmpty {
      toJoin = finishedThreads
      finishedThreads.removeAll(keepingCapacity: true)
    }
    if closed {
      pthread_mutex_unlock(&mutex)
      for h in toJoin { pthread_join(h, nil) }
      throw ExactError.code("E_CANCELLED", "library is closing")
    }
    if idle > pendingJobCountLocked() {
      jobs.append(job)
      pthread_cond_signal(&cond)
      pthread_mutex_unlock(&mutex)
      for h in toJoin { pthread_join(h, nil) }
      return
    }
    activeWorkers += 1
    pthread_mutex_unlock(&mutex)

    for h in toJoin { pthread_join(h, nil) }

    // No idle worker available: spawn a fresh worker handing `job` directly so concurrent
    // blocking calls run concurrently without an artificial cap.
    let arg = BlockingWorkerArg(pool: self, firstJob: job)
    let raw = Unmanaged.passRetained(arg).toOpaque()
    #if canImport(Darwin)
      var handle: pthread_t?
    #else
      var handle = pthread_t()
    #endif
    let rc = pthread_create(&handle, nil, blockingWorkerEntry, raw)
    if rc != 0 {
      Unmanaged<BlockingWorkerArg>.fromOpaque(raw).release()
      pthread_mutex_lock(&mutex)
      activeWorkers -= 1
      pthread_mutex_unlock(&mutex)
      throw ExactError.code("E_THREAD", "pthread_create failed with code \(rc)")
    }
    #if canImport(Darwin)
      if let handle {
        pthread_mutex_lock(&mutex)
        threads.append(handle)
        pthread_mutex_unlock(&mutex)
      }
    #else
      pthread_mutex_lock(&mutex)
      threads.append(handle)
      pthread_mutex_unlock(&mutex)
    #endif
  }

  fileprivate func workerLoop(firstJob: (@Sendable () -> Void)?) {
    firstJob?()
    let me = pthread_self()
    pthread_mutex_lock(&mutex)
    while true {
      if let next = popJobLocked() {
        pthread_mutex_unlock(&mutex)
        next()
        pthread_mutex_lock(&mutex)
        continue
      }
      if closed {
        break
      }
      idle += 1
      var ts = timespec()
      #if canImport(Darwin)
        var tv = timeval()
        gettimeofday(&tv, nil)
        ts.tv_sec = tv.tv_sec + idleTimeoutSecs
        ts.tv_nsec = Int(tv.tv_usec) * 1000
      #else
        clock_gettime(CLOCK_REALTIME, &ts)
        ts.tv_sec += idleTimeoutSecs
      #endif
      let waitRc = pthread_cond_timedwait(&cond, &mutex, &ts)
      idle -= 1
      if let next = popJobLocked() {
        pthread_mutex_unlock(&mutex)
        next()
        pthread_mutex_lock(&mutex)
        continue
      }
      if closed || waitRc == ETIMEDOUT {
        break
      }
    }
    activeWorkers -= 1
    if !closed {
      if let idx = threads.firstIndex(where: { pthread_equal($0, me) != 0 }) {
        let removed = threads.remove(at: idx)
        finishedThreads.append(removed)
      }
    }
    pthread_mutex_unlock(&mutex)
  }

  func shutdown() {
    pthread_mutex_lock(&mutex)
    closed = true
    pthread_cond_broadcast(&cond)
    let live = threads
    let done = finishedThreads
    threads.removeAll()
    finishedThreads.removeAll()
    pthread_mutex_unlock(&mutex)

    for h in done {
      pthread_join(h, nil)
    }
    for h in live {
      pthread_join(h, nil)
    }
  }
}

/// Runs `work` off Exact's turn thread on this opening's warm blocking pool and resumes on the
/// turn thread when finished. The opening waits for all workers to finish when closing (P12).
public func blocking<T: Sendable>(
  _ work: @escaping @Sendable () throws -> T
) async throws -> T {
  guard let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  let waiter = Waiter<T>()
  try runtime.submitBlocking {
    let outcome: Result<T, any Error>
    do {
      outcome = .success(try work())
    } catch {
      outcome = .failure(error)
    }
    waiter.resolve(outcome)
  }
  return try await waiter.wait()
}
