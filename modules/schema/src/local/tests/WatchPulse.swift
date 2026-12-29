import Foundation

struct PulseReading: Sendable {
  let state: String
  let bpm: Double
  let ageSeconds: Double
}

@main struct LiveWorkout {
  @MainActor static func main() async throws {
    alarm(5)
    try await restart(.ended)
    try await restart(.failedWhileStopping)
    try await restart(.failedWhileEnding)
    try await failedStart()
    await activation()
    await lostReachability()
    await openingAndSilence()
    try await stopDuringAuthorization()
    let watch = WorkoutFeed(visible: false)
    var hidden: Data?
    watch.request(Pulse(.connecting).request) { hidden = $0 }
    precondition(hidden == Data())
    watch.display.visible = true
    let phone = PulseSubscription()
    var wrist = watch.display.open().makeAsyncIterator()
    var page = phone.open().makeAsyncIterator()
    phone.follow(active: { true }, reachable: { true }, send: watch.request)
    let idle = await page.next()
    precondition(idle?.state == "idle")

    let time = Date()
    watch.update(Pulse(.waiting))
    watch.update(Pulse(.live, bpm: 93, measured: time.addingTimeInterval(-12)))
    let old = await page.next()
    precondition(old?.state == "stale" && old?.ageSeconds ?? 0 >= 12)

    let newest = Pulse(.live, bpm: 107, measured: time)
    watch.update(newest)
    watch.update(Pulse(.live, bpm: 99, measured: time.addingTimeInterval(-1)))
    watch.update(Pulse(.live, bpm: 125, measured: time))
    let local = await wrist.next()
    let remote = await page.next()
    precondition(local?.bpm == 107 && remote?.bpm == 107)
    precondition(remote?.state == "live")
    let boundary = newest.reading(at: time.addingTimeInterval(10))
    precondition(boundary.state == "stale" && boundary.ageSeconds == 10)

    watch.update(Pulse(.stopped))
    let stopped = await page.next()
    precondition(stopped?.state == "stopped" && stopped?.bpm == 0)
    let finished = await page.next()
    precondition(finished == nil)

    watch.update(newest)
    let other = PulseSubscription()
    var reopened = other.open().makeAsyncIterator()
    other.follow(active: { true }, reachable: { true }, send: watch.request)
    let resumed = await reopened.next()
    precondition(resumed?.bpm == 107)
    watch.disconnect()
    let lost = await reopened.next()
    let done = await reopened.next()
    precondition(lost?.state == "disconnected" && lost?.bpm == 0 && done == nil)
    let retired = PulseSubscription()
    var closed = retired.open().makeAsyncIterator()
    retired.follow(
      active: { true }, reachable: { true },
      send: { _, reply in
        retired.end()
        reply(try! JSONEncoder().encode(newest))
      })
    let last = await closed.next()
    precondition(last?.state == "disconnected")
  }

  @MainActor static func stopDuringAuthorization() async throws {
    let watch = WorkoutFeed(visible: true)
    var wrist = watch.display.open().makeAsyncIterator()
    let (sheet, opened) = AsyncStream<CheckedContinuation<Void, Error>>.makeStream()
    var prompts = sheet.makeAsyncIterator()
    let first = Task {
      try await watch.start {
        try await withCheckedThrowingContinuation { opened.yield($0) }
      } begin: {
        preconditionFailure("Started after Stop")
      }
    }
    let answer = await prompts.next()!
    watch.update(Pulse(.stopped))
    let stopped = await wrist.next()
    precondition(stopped?.state == "stopped")

    let restart = Task {
      try await watch.start {
        preconditionFailure("Opened another sheet")
      } begin: {
        watch.update(Pulse(.waiting))
      }
    }
    let starting = await wrist.next()
    precondition(starting?.state == "starting")
    answer.resume()
    try await first.value
    try await restart.value
    precondition(watch.display.latest.phase == .waiting)

    watch.update(Pulse(.stopped))
    let cancelled = Task {
      try await watch.start {
        try await withCheckedThrowingContinuation { opened.yield($0) }
      } begin: {
        preconditionFailure("Started after cancellation")
      }
    }
    let dismissed = await prompts.next()!
    watch.update(Pulse(.stopped))
    dismissed.resume(throwing: CancellationError())
    try await cancelled.value
    precondition(watch.display.latest.phase == .stopped)
  }

  @MainActor static func lostReachability() async {
    for duringReply in [false, true] {
      let phone = PulseSubscription()
      var page = phone.open().makeAsyncIterator()
      var reachable = true
      let sample = Pulse(.live, bpm: 110, measured: Date())
      phone.follow(
        active: { true }, reachable: { reachable },
        send: { _, reply in
          reachable = false
          if duringReply { reply(try! JSONEncoder().encode(sample)) }
        })
      if !duringReply {
        phone.follow(
          active: { true }, reachable: { false },
          send: { _, _ in preconditionFailure("Sent after losing the watch") })
      }
      let last = await page.next()
      precondition(last?.state == "disconnected" && last?.bpm == 0)
      let done = await page.next()
      precondition(done == nil)
    }
  }

  @MainActor static func openingAndSilence() async {
    let timeout = Duration.milliseconds(20)
    let unreachable = PulseSubscription(timeout: timeout)
    var waiting = unreachable.open().makeAsyncIterator()
    unreachable.follow(
      active: { true }, reachable: { false },
      send: { _, _ in
        preconditionFailure("Sent to an unreachable watch")
      })
    let initial = await waiting.next()
    precondition(initial?.state == "connecting")
    let lost = await waiting.next()
    let finished = await waiting.next()
    precondition(lost?.state == "disconnected" && finished == nil)

    let phone = PulseSubscription(timeout: timeout)
    var page = phone.open().makeAsyncIterator()
    phone.follow(
      active: { false }, reachable: { true },
      send: { _, _ in
        preconditionFailure("Sent before activation")
      })
    let opening = await page.next()
    precondition(opening?.state == "connecting")
    var calls = 0
    let sample = Pulse(.live, bpm: 110, measured: Date())
    phone.follow(
      active: { true }, reachable: { true },
      send: { _, reply in
        calls += 1
        if calls == 1 { reply(try! JSONEncoder().encode(sample)) }
      })
    let live = await page.next()
    precondition(live?.bpm == 110 && calls == 2)
    let silent = await page.next()
    let done = await page.next()
    precondition(silent?.state == "disconnected" && silent?.bpm == 0 && done == nil)
  }
}
