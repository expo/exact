// Test-only Swift apps exercising ExactApp's executor, batch limits, table rules, and value codec.

import CExactLibrary
import Darwin
import ExactApp

private func currentTid() -> UInt64 {
  var tid: UInt64 = 0
  pthread_threadid_np(nil, &tid)
  return tid
}

private final class TestProbe: @unchecked Sendable {
  private var mutex = pthread_mutex_t()
  var readAtClose: Int32 = -1
  var resumeCount: UInt32 = 0

  init() {
    pthread_mutex_init(&mutex, nil)
  }

  deinit {
    pthread_mutex_destroy(&mutex)
  }

  func setReadAtClose(_ ok: Bool) {
    pthread_mutex_lock(&mutex)
    readAtClose = ok ? 1 : 0
    pthread_mutex_unlock(&mutex)
  }

  func takeReadAtClose() -> Int32 {
    pthread_mutex_lock(&mutex)
    let value = readAtClose
    readAtClose = -1
    pthread_mutex_unlock(&mutex)
    return value
  }

  func resetResumes() {
    pthread_mutex_lock(&mutex)
    resumeCount = 0
    pthread_mutex_unlock(&mutex)
  }

  func recordResume() {
    pthread_mutex_lock(&mutex)
    resumeCount += 1
    pthread_mutex_unlock(&mutex)
  }

  func loadResumes() -> UInt32 {
    pthread_mutex_lock(&mutex)
    let value = resumeCount
    pthread_mutex_unlock(&mutex)
    return value
  }
}

/// Test-only probe read by Rust tests after `close()`. Not part of `ExactApp`.
private let probe = TestProbe()

private struct StopEarly: Error {}

private final class Careless: App {
  private var heldTable: Table?
  private var lentOutcome: Result<Value, any Error>?
  private var borrower: CheckedContinuation<Value, any Error>?

  init(afterFailure: Bool) {}

  deinit {
    if let table = heldTable {
      let ok = (try? table.read { $0.count }) != nil
      probe.setReadAtClose(ok)
    }
  }

  func call(source: String, args: [Value], tables: [Table]) async throws -> Value {
    switch source {
    case "keep twice":
      let table = tables[0]
      let keptTwo: Kept = try await {
        async let first = table.keep()
        async let second = table.keep()
        _ = try await first
        return try await second
      }()
      // `first` has left scope, so a premature `EXACT_RELEASE` would free `table` before the
      // reply arrives on the next turn.
      _ = try? await HTTP.get("https://notes.test/").send()
      let total = keptTwo.withUnsafeBytes { bytes -> Int in
        guard let base = bytes.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
        var sum = 0
        for i in 0..<bytes.count { sum += Int(base[i]) }
        return sum
      }
      return .number(Double(total))

    case "keep and cancel":
      let table = tables[0]
      async let keptTwo = table.keep()
      // Start a second concurrent `keep()` in this same turn, then cancel it before the turn
      // ends so Exact receives one `EXACT_KEEP` and `EXACT_KEPT` finds one live waiter.
      do {
        try await withThrowingTaskGroup(of: Void.self) { group in
          group.addTask {
            _ = try await table.keep()
          }
          group.addTask {
            await Task.yield()
            throw StopEarly()
          }
          for try await _ in group {}
        }
      } catch is StopEarly {}
      let kept = try await keptTwo
      _ = try? await HTTP.get("https://notes.test/").send()
      let total = kept.withUnsafeBytes { bytes -> Int in
        guard let base = bytes.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return 0 }
        var sum = 0
        for i in 0..<bytes.count { sum += Int(base[i]) }
        return sum
      }
      return .number(Double(total))

    case "send":
      for _ in 0..<3 {
        _ = try await HTTP.get("https://notes.test/").send()
      }
      return .number(3)

    case "sign out":
      ExactApp.reopen()
      return .number(0)

    case "spin":
      while !Task.isCancelled {
        await Task.yield()
      }
      return .number(0)

    case "spin uncooperative":
      while true {
        await Task.yield()
      }

    case "large":
      return .text(String(repeating: "x", count: Int(EXACT_BYTES)))

    case "large boundary":
      // 28 bytes of record overhead + 16_777_122 = 16_777_150, in [EXACT_BYTES - 68, EXACT_BYTES - 64].
      return .text(String(repeating: "x", count: Int(EXACT_BYTES) - 64 - 28 - 2))

    case "large post":
      let body = [UInt8](repeating: 0, count: Int(EXACT_BYTES))
      do {
        _ = try await HTTP.post("https://notes.test/", body: body).send()
        return .number(0)
      } catch {
        return .number(1)
      }

    case "large post boundary":
      // 75 bytes of SEND record overhead + 16_777_075 = 16_777_150.
      let body = [UInt8](repeating: 0, count: Int(EXACT_BYTES) - 64 - 75 - 2)
      do {
        _ = try await HTTP.post("https://notes.test/", body: body).send()
        return .number(0)
      } catch {
        return .number(1)
      }

    case "deep":
      let depth = args.first?.number.map(Int.init) ?? 100
      var value: Value = .unit
      for _ in 0..<depth {
        value = .some(value)
      }
      return value

    case "lend":
      let outcome: Result<Value, any Error>
      do {
        _ = try await HTTP.get("https://notes.test/").send()
        outcome = .success(.unit)
      } catch {
        outcome = .failure(error)
      }
      if let borrower = self.borrower {
        self.borrower = nil
        borrower.resume(with: outcome)
      } else {
        self.lentOutcome = outcome
      }
      return .unit

    case "borrow":
      if let outcome = self.lentOutcome {
        self.lentOutcome = nil
        return try outcome.get()
      }
      return try await withCheckedThrowingContinuation { continuation in
        self.borrower = continuation
      }

    case "flood":
      let count = args.first?.number.map(Int.init) ?? 40_000
      try await withThrowingTaskGroup(of: Void.self) { group in
        for _ in 0..<count {
          group.addTask {
            _ = try await HTTP.get("https://notes.test/").send()
          }
        }
        for try await _ in group {}
      }
      return .number(0)

    case "burst":
      try await withThrowingTaskGroup(of: Void.self) { group in
        for _ in 0..<5 {
          group.addTask {
            _ = try await HTTP.get("https://notes.test/").send()
          }
        }
        for try await _ in group {}
      }
      return .number(5)

    case "hold":
      heldTable = tables[0]
      let length = try tables[0].read { $0.count }
      return .number(Double(length))

    case "read stale":
      guard let table = heldTable else {
        throw ExactError.code("E_MISSING", "no table held")
      }
      let length = try table.read { $0.count }
      return .number(Double(length))

    case "keep stale":
      guard let table = heldTable else {
        throw ExactError.code("E_MISSING", "no table held")
      }
      _ = try await table.keep()
      return .number(0)

    case "read on thread":
      let table = tables[0]
      let failedOnThread = try await thread {
        do {
          _ = try table.read { $0.count }
          return false
        } catch let error as ExactError {
          return error.code == "E_TABLE"
        }
      }
      return .bool(failedOnThread)

    case "thread checks":
      let entryTid = currentTid()
      let helperTid = await asyncHelper()
      await Task.yield()
      let afterYieldTid = currentTid()
      async let childTidValue = currentTid()
      let asyncLetTid = await childTidValue
      let groupTid = await withTaskGroup(of: UInt64.self) { group in
        group.addTask { currentTid() }
        var found: UInt64 = 0
        for await tid in group { found = tid }
        return found
      }
      _ = try await HTTP.get("https://notes.test/").send()
      let afterHttpTid = currentTid()
      let workerTid = try await thread { currentTid() }
      let afterThreadTid = currentTid()
      // An unstructured Task started by the author runs on the global pool; awaiting it
      // wakes Exact via `host.wake` and resumes on the turn thread.
      let authorTask = Task { () -> UInt64 in
        currentTid()
      }
      let authorTaskTid = await authorTask.value
      let afterAuthorTaskTid = currentTid()
      return .record([
        .bool(helperTid == entryTid),
        .bool(afterYieldTid == entryTid),
        .bool(asyncLetTid == entryTid),
        .bool(groupTid == entryTid),
        .bool(afterHttpTid == entryTid),
        .bool(workerTid != entryTid),
        .bool(afterThreadTid == entryTid),
        .bool(authorTaskTid != entryTid),
        .bool(afterAuthorTaskTid == entryTid),
        .number(Double(entryTid & 0xFFFF_FFFF)),
      ])

    default:
      throw ExactError.code("E_ARGUMENTS", source)
    }
  }

  private func asyncHelper() async -> UInt64 {
    currentTid()
  }
}

private final class Waiting: App {
  init(afterFailure: Bool) {}

  func call(source: String, args: [Value], tables: [Table]) async throws -> Value {
    _ = try await HTTP.get("https://notes.test/").send()
    probe.recordResume()
    return .unit
  }
}

private enum CarelessLibrary {
  static let table: LibraryTable = makeLibrary(
    exports: Export.encode([]),
    functions: [],
    open: { host in ExactApp.open(Careless.self, host: host) }
  )
}

private enum WaitingLibrary {
  static let table: LibraryTable = makeLibrary(
    exports: Export.encode([]),
    functions: [],
    open: { host in ExactApp.open(Waiting.self, host: host) }
  )
}

@_cdecl("exact_library_careless_swift")
public func exactLibraryCarelessSwift(_: UnsafePointer<exact_platform>?) -> UnsafePointer<
  exact_library
> {
  CarelessLibrary.table.pointer
}

@_cdecl("exact_library_waiting_swift")
public func exactLibraryWaitingSwift(_: UnsafePointer<exact_platform>?) -> UnsafePointer<
  exact_library
> {
  WaitingLibrary.table.pointer
}

@_cdecl("swift_careless_take_read_at_close")
public func swiftCarelessTakeReadAtClose() -> Int32 {
  probe.takeReadAtClose()
}

@_cdecl("swift_waiting_reset_resumes")
public func swiftWaitingResetResumes() {
  probe.resetResumes()
}

@_cdecl("swift_waiting_load_resumes")
public func swiftWaitingLoadResumes() -> UInt32 {
  probe.loadResumes()
}

/// Decodes `input` with `ExactApp.Value` and re-encodes it into `out`. Returns the encoded byte
/// count, or -1 if decoding failed or `out` is too small.
@_cdecl("swift_value_roundtrip")
public func swiftValueRoundtrip(
  _ input: UnsafePointer<UInt8>?,
  _ inputLength: Int,
  _ out: UnsafeMutablePointer<UInt8>?,
  _ outCapacity: Int
) -> Int {
  let buffer =
    inputLength == 0
    ? UnsafeRawBufferPointer(start: nil, count: 0)
    : UnsafeRawBufferPointer(start: input, count: inputLength)
  guard let decoded = Value.decode(buffer), let encoded = try? decoded.encoded() else { return -1 }
  guard encoded.count <= outCapacity else { return -1 }
  if !encoded.isEmpty, let out {
    encoded.withUnsafeBytes { src in
      if let base = src.baseAddress {
        UnsafeMutableRawPointer(out).copyMemory(from: base, byteCount: encoded.count)
      }
    }
  }
  return encoded.count
}

/// Encodes the same sample record as `app-library/sdk/src/value.rs` into `out`.
@_cdecl("swift_value_encode_sample")
public func swiftValueEncodeSample(
  _ out: UnsafeMutablePointer<UInt8>?,
  _ outCapacity: Int
) -> Int {
  let sample = Value.record([
    .number(-1.5),
    .bool(true),
    .text("héllo"),
    .unit,
    .none,
    .some(.list([.text(""), .number(9e15)])),
  ])
  guard let encoded = try? sample.encoded(), encoded.count <= outCapacity else { return -1 }
  if let out {
    encoded.withUnsafeBytes { src in
      if let base = src.baseAddress {
        UnsafeMutableRawPointer(out).copyMemory(from: base, byteCount: encoded.count)
      }
    }
  }
  return encoded.count
}
