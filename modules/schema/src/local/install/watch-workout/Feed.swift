import Foundation

@MainActor
final class WorkoutFeed {
  let display = PulseDisplay(.idle)
  private var pending: ((Data) -> Void)?
  private var timeout: Task<Void, Never>?

  private var authorization: Task<Void, Error>?

  init(visible: Bool) { display.visible = visible }

  func start(authorize: @escaping () async throws -> Void, begin: () throws -> Void) async throws {
    let starting = Pulse(.starting)
    update(starting)
    // Stop cannot dismiss the system sheet. A restart can use its answer.
    let request =
      authorization
      ?? Task {
        defer { authorization = nil }
        try await authorize()
      }
    authorization = request
    let result = await request.result
    guard display.latest.revision == starting.revision else { return }
    try result.get()
    try Task.checkCancellation()
    try begin()
  }

  func update(_ pulse: Pulse) {
    if let date = pulse.measured {
      guard pulse.bpm.isFinite, pulse.bpm > 0, date > (display.latest.measured ?? .distantPast)
      else { return }
    }
    display.show(pulse)
    answer()
  }

  // One outstanding request. Reply on a change or confirm reachability after five seconds.
  func request(_ data: Data, reply: @escaping (Data) -> Void) {
    guard display.visible, data.starts(with: Pulse.prefix) else { return reply(Data()) }
    disconnect()
    pending = reply
    guard data == display.latest.request else { return answer() }
    timeout = Task { [weak self] in
      do { try await Task.sleep(for: .seconds(5)) } catch { return }
      self?.answer()
    }
  }

  private func answer() {
    guard let reply = pending else { return }
    pending = nil
    timeout?.cancel()
    reply((try? JSONEncoder().encode(display.latest)) ?? Data())
  }

  func disconnect() {
    timeout?.cancel()
    pending?(Data())
    pending = nil
  }
}
