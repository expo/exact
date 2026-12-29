import Foundation

struct PulseReading: Sendable {
  let state: String
  let bpm: Double
  let ageSeconds: Double
}

@main struct LiveWorkout {
  @MainActor static func main() async {
    let watch = WorkoutFeed()
    let phone = PulseSubscription()
    var wrist = watch.display.open().makeAsyncIterator()
    var page = phone.display.open().makeAsyncIterator()
    phone.follow { request, reply in watch.request(request, reply: reply) }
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
    var reopened = other.display.open().makeAsyncIterator()
    other.follow { request, reply in watch.request(request, reply: reply) }
    let resumed = await reopened.next()
    precondition(resumed?.bpm == 107)
    watch.disconnect()
    let lost = await reopened.next()
    let done = await reopened.next()
    precondition(lost?.state == "disconnected" && lost?.bpm == 0 && done == nil)
    let retired = PulseSubscription()
    retired.follow { _, reply in
      retired.end()
      reply(try! JSONEncoder().encode(newest))
    }
    precondition(retired.display.latest.phase == .disconnected)
  }
}
