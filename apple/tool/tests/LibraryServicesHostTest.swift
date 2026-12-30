// Swift host lifecycle, teardown, zero-deadlock, and concurrency tests for
// `apple/native-views/LibraryServices.swift` (`LLP 1279 step 5`, `P12`).

import Foundation
import LocalAuthentication

// Stubs required by `LibraryServices.swift` when compiled standalone.
func exactLibraryAppGroupId() -> String? { nil }
func exactLibraryBackgroundOp(
  _: AnyObject?, _: UInt8, _: String, _: String, _: String, _: Int64, _: Bool, _: Bool
) -> String? { nil }

private func check(_ cond: Bool, _ msg: String) {
  if !cond {
    fputs("FAIL: \(msg)\n", stderr)
    exit(1)
  }
}

private final class AtomicBox: @unchecked Sendable {
  private let lock = NSLock()
  var ok = false
  var msg = ""
  var count = 0
  let sem = DispatchSemaphore(value: 0)

  func finish(ok: Bool, msg: String) {
    lock.withLock {
      self.ok = ok
      self.msg = msg
      self.count += 1
    }
    sem.signal()
  }
}

private let pickDoneCb: PickContinuation.Done = { ctx, ok, ptr, len in
  guard let ctx else { return }
  let box = Unmanaged<AtomicBox>.fromOpaque(ctx).takeUnretainedValue()
  let text =
    (ptr != nil && len > 0)
    ? String(decoding: UnsafeBufferPointer(start: ptr!, count: len), as: UTF8.self)
    : ""
  box.finish(ok: ok, msg: text)
}

private final class ExpireLog: @unchecked Sendable {
  private let lock = NSLock()
  var fires: [Bool] = []
  func record(_ fired: Bool) { lock.withLock { fires.append(fired) } }
}

private let expireCb: ExpireBox.Callback = { ctx, fired in
  guard let ctx else { return }
  Unmanaged<ExpireLog>.fromOpaque(ctx).takeUnretainedValue().record(fired)
}

@main
struct LibraryServicesHostTest {
  static func main() {
    testExpireBoxOwnership()
    testExactBgCancelConcurrency()
    testHostTeardownAndScopedCancellation()
    testRunOnMainAbortableNeverDeadlocksOnStop()
    print("LibraryServicesHostTest passed")
  }

  static func testExpireBoxOwnership() {
    let log = ExpireLog()
    let raw = Unmanaged.passUnretained(log).toOpaque()
    do {
      let b1 = ExpireBox(raw, expireCb)
      b1.fire()
      b1.fire()  // second fire is a no-op
    }
    do {
      let _ = ExpireBox(raw, expireCb)  // deinit without fire -> cb(raw, false)
    }
    do {
      let b3 = ExpireBox(raw, expireCb)
      b3.disarm()  // failure path -> zero callbacks
    }
    check(log.fires == [true, false], "ExpireBox fires mismatch: \(log.fires)")
  }

  static func testExactBgCancelConcurrency() {
    let group = DispatchGroup()
    let q = DispatchQueue.global(qos: .userInitiated)
    for _ in 0..<200 {
      let cancel = ExactBgCancel()
      group.enter()
      q.async {
        cancel.trigger()
        group.leave()
      }
      cancel.close()
      cancel.trigger()  // late trigger after close must be a safe no-op
      group.wait()
    }
    check(test_bg_cancel_uaf_count() == 0, "ExactBgCancel triggered after free")
    check(test_bg_cancel_double_free_count() == 0, "ExactBgCancel double-freed")
    check(test_bg_cancel_live_count() == 0, "ExactBgCancel leaked handles")
  }

  static func testHostTeardownAndScopedCancellation() {
    let host = ExactLibraryServicesHost(presenter: nil)
    let pusher = test_life_pusher_new()!
    host.attachLifePusher(pusher)

    // Scoped auth tracking across two openings.
    let c11 = host.makeTrackedAuthContext(opening: 1, request: 1, prompt: "One")
    let c12 = host.makeTrackedAuthContext(opening: 1, request: 2, prompt: "Two")
    let c21 = host.makeTrackedAuthContext(opening: 2, request: 1, prompt: "Other")
    check(c11?.localizedReason == "One", "prompt not applied to LAContext")
    check(c12 != nil && c21 != nil, "expected tracked contexts")
    host.cancelAuth(opening: 1, request: 1)
    host.cancelAuth(opening: 1, request: 0)

    // Scoped picker cancellation across two openings + session stop.
    let b1 = AtomicBox()
    let b2 = AtomicBox()
    let p1 = PickContinuation(Unmanaged.passUnretained(b1).toOpaque(), pickDoneCb)
    let p2 = PickContinuation(Unmanaged.passUnretained(b2).toOpaque(), pickDoneCb)
    host.startPick(opening: 1, request: 10, isDir: false, multiple: false, types: [], continuation: p1)
    host.startPick(opening: 2, request: 20, isDir: false, multiple: false, types: [], continuation: p2)

    host.cancelPick(opening: 1, request: 10)
    check(b1.sem.wait(timeout: .now() + .seconds(2)) == .success, "opening 1 picker did not cancel")
    check(!b1.ok && b1.msg.hasPrefix("E_CANCELLED:"), "unexpected b1 msg: \(b1.msg)")
    check(b2.count == 0, "cancelling opening 1 must not cancel opening 2 picker")

    // Start an activity on macOS so stop() ends it cleanly.
    let task = host.beginBackgroundTask(name: "flush") { _ in }
    check(task != nil, "beginBackgroundTask should succeed before stop")

    // Stop the session: cancels remaining opening 2 picker, frees lifePusher once, rejects new ops.
    host.stop()
    host.stop()  // idempotent
    check(b2.sem.wait(timeout: .now() + .seconds(2)) == .success, "stop did not cancel opening 2 picker")
    check(!b2.ok && b2.msg.hasPrefix("E_CANCELLED:"), "unexpected b2 msg: \(b2.msg)")
    check(host.makeTrackedAuthContext(opening: 3, request: 1, prompt: nil) == nil, "closed host must refuse auth")
    check(host.beginBackgroundTask(name: "after-stop") { _ in } == nil, "closed host must refuse tasks")
    check(test_life_free_count() == 1, "lifePusher must be freed strictly once")
    check(test_life_uaf_count() == 0, "lifePusher used after free")
  }

  static func testRunOnMainAbortableNeverDeadlocksOnStop() {
    // We are ON the main thread and NOT pumping RunLoop.main.
    // A worker thread calling `runOnMainAbortable` would deadlock forever under `DispatchQueue.main.sync`,
    // whereas `runOnMainAbortable` must unblock promptly when the main thread calls `host.stop()`.
    let host = ExactLibraryServicesHost(presenter: nil)
    let started = DispatchSemaphore(value: 0)
    let finished = DispatchSemaphore(value: 0)
    let gotValue = AtomicBox()
    DispatchQueue.global(qos: .userInitiated).async {
      started.signal()
      let res = host.runOnMainAbortable { 42 }
      gotValue.finish(ok: res == nil, msg: "\(String(describing: res))")
      finished.signal()
    }
    check(started.wait(timeout: .now() + .seconds(2)) == .success, "worker did not start")
    // Brief yield so the worker enters `mainCond.wait()`, then main thread tears down without pumping main queue.
    Thread.sleep(forTimeInterval: 0.02)
    host.stop()
    check(
      finished.wait(timeout: .now() + .seconds(2)) == .success,
      "runOnMainAbortable deadlocked when main thread called stop()"
    )
    check(gotValue.ok, "aborted runOnMainAbortable must return nil, got \(gotValue.msg)")
  }
}
