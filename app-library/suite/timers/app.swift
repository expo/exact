import ExactApp

final class TimersApp {
  func waitFor(_ ms: Double) async throws -> String {
    let want = UInt64(max(0.0, ms))
    let t0 = ExactInstant.now()
    try await sleep(milliseconds: want)
    if t0.elapsedMilliseconds < want {
      throw ExactError.code("E_EARLY", "timer fired before its deadline")
    }
    return "slept:\(want)"
  }

  func raceTimeout() async throws -> String {
    do {
      try await withTimeout(milliseconds: 50) {
        try await sleep(for: .seconds(5))
      }
      return "finished"
    } catch is ExactTimeoutError {
      return "timed-out"
    }
  }

  func checkClock() async throws -> String {
    let wall0 = nowMs()
    let t0 = ExactInstant.now()
    let a = randomBytes(16)
    try await sleep(milliseconds: 10)
    let b = randomBytes(16)
    if wall0 > 1_600_000_000_000 && t0.elapsedMilliseconds >= 10 && a != b {
      return "clock-ok"
    }
    return "clock-bad"
  }
}

let exactApp = exactExport(TimersApp.self, "waitFor", "raceTimeout", "checkClock")
